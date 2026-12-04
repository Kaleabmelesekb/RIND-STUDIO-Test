//! The clip inspector (Rind's look): a panel at the right of the dock's Clip tab with what the editor beside it does not
//! show: the clip's size, a transpose row, the note edits, the audio fades, mute and duplicate. Every control is a
//! touch-sized chip; the panel scrolls when the dock is short.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{
    Align2, Color32, Id, Painter, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2,
    vec2,
};

use crate::metrics::{FontSize, Metrics};
use crate::song::{Clip, LaneKind, PPQ};
use crate::ui::clip_ops::{self, NoteOp};
use crate::ui::clips::{self, ClipRef};
use crate::ui::views::AppCtx;
use crate::ui::{UiCtx, focus, tokens, widgets};

/// The panel's width, in U (about 270 px at 32 px a U).
pub const WIDTH_U: f32 = 8.4;
/// The editor's width, in U, under which there is no room for the panel beside it.
pub const MIN_EDITOR_U: f32 = 24.0;
/// A chip's height, in U: over 40 points, so a finger hits it.
const CHIP_U: f32 = 1.3;
const GAP_U: f32 = 0.3;
const PAD_U: f32 = 0.5;
/// What a fade chip moves a fade by, in beats.
const FADE_STEP: f64 = 0.25;

/// The panel's width shut, a rail the editor's own width barely notices, in U.
const RAIL_U: f32 = 1.25;

/// Whether the panel is open. Shut at first: the editor keeps the room, and the rail opens it with a tap.
static OPEN: AtomicBool = AtomicBool::new(false);

/// Whether the panel is open.
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// The panel's rect in the Clip tab's `editor` area, and the area left for the editor: `None` while the area is too
/// narrow for both, or outside Rind's look. Shut, the panel is a rail.
pub fn split(editor: Rect, m: &Metrics) -> Option<(Rect, Rect)> {
    if !tokens::styled() || editor.width() < m.u(MIN_EDITOR_U) {
        return None;
    }
    let w = m.u(if is_open() { WIDTH_U } else { RAIL_U });
    Some((
        editor.with_min_x(editor.right() - w),
        editor.with_max_x(editor.right() - w),
    ))
}

/// What a chip asks of the clip.
#[derive(Clone, Copy, PartialEq)]
enum Op {
    Note(NoteOp),
    FadeIn(f64),
    FadeOut(f64),
    Mute,
    Duplicate,
    /// Splits the clip at the playhead.
    Split,
    Delete,
}

/// What the inspector asks of the app after a frame.
#[derive(Default)]
pub struct Out {
    /// The song changed.
    pub edited: bool,
    /// The clip is to be deleted (the playlist's own delete, which notes what that left empty).
    pub delete: bool,
}

/// A chevron button in `at`: pointing right (shut it) or left (open it); true on a tap.
fn chevron(ui: &Ui, at: Rect, id: Id, right: bool, look: &Look, m: &Metrics) -> bool {
    let hit = ui.interact(at, id, Sense::click());
    let ink = if hit.hovered() { look.text } else { look.dim };
    let (c, arm) = (at.center(), m.u(0.25));
    let dir = if right { -1.0 } else { 1.0 };
    let tip = pos2(c.x - dir * arm * 0.6, c.y);
    let stroke = Stroke::new(1.5 / m.ppp(), ink);
    ui.painter()
        .line_segment([tip + vec2(dir * arm, -arm), tip], stroke);
    ui.painter()
        .line_segment([tip + vec2(dir * arm, arm), tip], stroke);
    hit.clicked()
}

/// The shut panel: a rail down the editor's right with a chevron and `INFO` standing on it; a tap opens the panel.
fn rail(ui: &Ui, rect: Rect, look: &Look, m: &Metrics) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, look.panel);
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0 / m.ppp(), Color32::from_white_alpha(14)),
    );
    let at = Rect::from_min_size(
        rect.left_top() + vec2(0.0, m.u(0.2)),
        vec2(rect.width(), m.u(1.1)),
    );
    if chevron(ui, at, Id::new("inspector open"), false, look, m) {
        OPEN.store(true, Ordering::Relaxed);
    }
    for (i, c) in "INFO".chars().enumerate() {
        ui.painter().text(
            pos2(rect.center().x, rect.top() + m.u(2.0 + 0.7 * i as f32)),
            Align2::CENTER_CENTER,
            c,
            m.font_id(FontSize::Pt8),
            look.dim,
        );
    }
    let whole = ui.interact(rect, Id::new("inspector rail"), Sense::click());
    if whole.clicked() {
        OPEN.store(true, Ordering::Relaxed);
    }
}

/// A beat count as text: whole numbers plain, else two decimals.
fn beats_text(beats: f64) -> String {
    if (beats - beats.round()).abs() < 1e-6 {
        format!("{}", beats.round() as i64)
    } else {
        format!("{beats:.2}")
    }
}

/// The clip's length, as `N bars` (a bar being `per_bar` beats) or, under one, `N beats`.
pub fn length_text(clip: &Clip, per_bar: u32) -> String {
    let beats = clip.visible_ticks() / f64::from(PPQ);
    let bars = beats / f64::from(per_bar.max(1));
    if bars >= 1.0 {
        format!("{} bars", beats_text(bars))
    } else {
        format!("{} beats", beats_text(beats))
    }
}

/// Applies `op` to the clip; whether it changed.
fn apply(clip: &mut Clip, op: Op) -> bool {
    match op {
        Op::Note(op) => clip_ops::apply(clip, op),
        Op::Mute => {
            clip.muted = !clip.muted;
            true
        }
        Op::FadeIn(by) | Op::FadeOut(by) => {
            let len = clip.visible_ticks() / f64::from(PPQ);
            let (fade_in, fade_out) = clip.fades();
            let (slot, now) = match op {
                Op::FadeIn(_) => (&mut clip.file.fade_in_beats, fade_in),
                _ => (&mut clip.file.fade_out_beats, fade_out),
            };
            let next = (now + by).clamp(0.0, len.max(0.0));
            let changed = (next - now).abs() > 1e-9;
            *slot = next;
            changed
        }
        Op::Duplicate | Op::Split | Op::Delete => false,
    }
}

struct Look {
    panel: Color32,
    raised: Color32,
    lit: Color32,
    text: Color32,
    dim: Color32,
    bg: Color32,
}

fn chip(
    ui: &Ui,
    rect: Rect,
    id: Id,
    label: &str,
    (lit, enabled): (bool, bool),
    look: &Look,
    m: &Metrics,
) -> bool {
    let painter = ui.painter();
    let response = focus::interact(
        ui,
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let (fill, ink) = match (lit, enabled) {
        (_, false) => (
            look.raised.gamma_multiply(0.5),
            look.dim.gamma_multiply(0.6),
        ),
        (true, _) => (look.lit, look.bg),
        _ => (look.raised, look.text),
    };
    let fill = if enabled && widgets::hovered(ui, &response) {
        widgets::brighter(fill, 1.2)
    } else {
        fill
    };
    painter.rect_filled(rect, tokens::radius(m, tokens::RADIUS_S), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        m.font_id(FontSize::Pt12),
        ink,
    );
    enabled && response.clicked()
}

/// A small dim heading.
fn heading(painter: &Painter, at: Rect, text: &str, look: &Look, m: &Metrics) {
    painter.text(
        pos2(at.left(), at.center().y),
        Align2::LEFT_CENTER,
        text,
        m.font_id(FontSize::Pt10),
        look.dim,
    );
}

/// Draws the inspector of clip `r` in `rect`; applies a tap's edit and reports it. `playhead` is where Split cuts.
pub fn show(ui: &mut Ui, rect: Rect, app: &mut AppCtx, r: ClipRef, playhead: u64) -> Out {
    let cx: &UiCtx = &app.cx;
    let (colors, m) = (&cx.theme.colors, cx.m);
    let look = Look {
        panel: colors.control_fill.to_color32(),
        raised: colors.module_fill.to_color32(),
        lit: colors.accent.to_color32(),
        text: colors.text.to_color32(),
        dim: colors.text.to_color32().gamma_multiply(0.6),
        bg: colors.background.to_color32(),
    };
    if !is_open() {
        rail(ui, rect, &look, m);
        return Out::default();
    }
    let per_bar = app.song.time_sig.bar_beats();
    let Some(channel) = app.song.channels.get(r.channel) else {
        return Out::default();
    };
    let kind = channel.lanes.get(r.lane).map(|l| l.kind);
    let stripe = crate::theme::channel_color(channel.hue, cx.theme).to_color32();
    let Some(clip) = clips::find(app.song, r) else {
        return Out::default();
    };
    let at = playhead as f64;
    let inside =
        f64::from(clip.start_tick) < at && at < f64::from(clip.start_tick) + clip.visible_ticks();
    let (muted, notes) = (clip.muted, clip_ops::has_notes(clip));
    let (fade_in, fade_out) = clip.fades();
    let title = match kind {
        Some(LaneKind::Notes) => "Notes",
        Some(LaneKind::Drums) => "Drums",
        Some(LaneKind::Audio) => "Audio",
        _ => "Automation",
    };
    let facts = format!(
        "{} · {} loop",
        length_text(clip, per_bar),
        beats_text(clip.loop_len_beats) + " beats"
    );
    let (chip_h, gap, pad) = (m.u(CHIP_U), m.u(GAP_U), m.u(PAD_U));

    // The panel: a raised sheet, rounded, with the channel colour along its top.
    let painter = ui.painter().clone();
    let sheet = rect.shrink2(vec2(gap / 2.0, gap / 2.0));
    painter.rect_filled(sheet, tokens::radius(m, tokens::RADIUS_M), look.panel);
    painter.rect_stroke(
        sheet,
        tokens::radius(m, tokens::RADIUS_M),
        Stroke::new(1.0 / m.ppp(), Color32::from_white_alpha(14)),
        StrokeKind::Inside,
    );
    // The close chevron, at the sheet's top right.
    let shut = Rect::from_min_size(
        pos2(sheet.right() - pad - m.u(1.1), sheet.top() + pad),
        vec2(m.u(1.1), m.u(1.1)),
    );
    if chevron(ui, shut, Id::new("inspector shut"), true, &look, m) {
        OPEN.store(false, Ordering::Relaxed);
    }
    let inner = sheet.shrink2(vec2(pad, pad));
    let mut op: Option<Op> = None;
    let mut clip_ui = ui.new_child(UiBuilder::new().max_rect(inner));
    clip_ui.set_clip_rect(clip_ui.clip_rect().intersect(sheet));
    ScrollArea::vertical()
        .id_salt(Id::new("clip inspector").with((r.channel, r.lane)))
        .auto_shrink([false, false])
        .show(&mut clip_ui, |ui| {
            let w = inner.width();
            let row = |ui: &mut Ui, h: f32| {
                let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                ui.add_space(gap);
                rect
            };
            // Header: a colour dot, the kind, and the facts line.
            let head = row(ui, m.u(1.0));
            ui.painter().circle_filled(
                pos2(head.left() + m.u(0.22), head.center().y),
                m.u(0.22),
                stripe,
            );
            ui.painter().text(
                pos2(head.left() + m.u(0.7), head.center().y),
                Align2::LEFT_CENTER,
                title,
                m.font_id(FontSize::Pt14),
                look.text,
            );
            let facts_row = row(ui, m.u(0.8));
            heading(ui.painter(), facts_row, &facts, &look, m);

            let id = Id::new(("inspector", r.channel, r.lane));
            // A row of `labels` chips sharing the width, each its own op; `lit` marks one on.
            let mut chips = |ui: &mut Ui, tag: &str, items: &[(String, Op, bool, bool)]| {
                let line = row(ui, chip_h);
                let n = items.len().max(1) as f32;
                let cw = (line.width() - gap * (n - 1.0)) / n;
                for (i, (label, o, lit, on)) in items.iter().enumerate() {
                    let at = Rect::from_min_size(
                        pos2(line.left() + i as f32 * (cw + gap), line.top()),
                        vec2(cw, chip_h),
                    );
                    if chip(ui, at, id.with((tag, i)), label, (*lit, *on), &look, m) {
                        op = Some(*o);
                    }
                }
            };

            if kind == Some(LaneKind::Notes) {
                let line = row(ui, m.u(0.8));
                heading(ui.painter(), line, "TRANSPOSE", &look, m);
                chips(
                    ui,
                    "tr",
                    &[
                        (
                            "−12".to_owned(),
                            Op::Note(NoteOp::Transpose(-12)),
                            false,
                            notes,
                        ),
                        (
                            "−1".to_owned(),
                            Op::Note(NoteOp::Transpose(-1)),
                            false,
                            notes,
                        ),
                        (
                            "+1".to_owned(),
                            Op::Note(NoteOp::Transpose(1)),
                            false,
                            notes,
                        ),
                        (
                            "+12".to_owned(),
                            Op::Note(NoteOp::Transpose(12)),
                            false,
                            notes,
                        ),
                    ],
                );
                chips(
                    ui,
                    "n1",
                    &[
                        (
                            "Quantize".to_owned(),
                            Op::Note(NoteOp::Quantize),
                            false,
                            notes,
                        ),
                        (
                            "Humanize".to_owned(),
                            Op::Note(NoteOp::Humanize),
                            false,
                            notes,
                        ),
                    ],
                );
                chips(
                    ui,
                    "n2",
                    &[
                        (
                            "Reverse".to_owned(),
                            Op::Note(NoteOp::Reverse),
                            false,
                            notes,
                        ),
                        ("Legato".to_owned(), Op::Note(NoteOp::Legato), false, notes),
                    ],
                );
                let line = row(ui, m.u(0.8));
                heading(ui.painter(), line, "NUDGE · LAYER", &look, m);
                chips(
                    ui,
                    "n3",
                    &[
                        (
                            "◀ 1/16".to_owned(),
                            Op::Note(NoteOp::Nudge(-(PPQ as i32) / 4)),
                            false,
                            notes,
                        ),
                        (
                            "1/16 ▶".to_owned(),
                            Op::Note(NoteOp::Nudge(PPQ as i32 / 4)),
                            false,
                            notes,
                        ),
                    ],
                );
                chips(
                    ui,
                    "n4",
                    &[
                        (
                            "+ Oct up".to_owned(),
                            Op::Note(NoteOp::Layer(12)),
                            false,
                            notes,
                        ),
                        (
                            "+ Oct down".to_owned(),
                            Op::Note(NoteOp::Layer(-12)),
                            false,
                            notes,
                        ),
                    ],
                );
                chips(
                    ui,
                    "n5",
                    &[
                        ("+ 5th".to_owned(), Op::Note(NoteOp::Layer(7)), false, notes),
                        ("+ 3rd".to_owned(), Op::Note(NoteOp::Layer(4)), false, notes),
                    ],
                );
            }
            if kind == Some(LaneKind::Audio) {
                let line = row(ui, m.u(0.8));
                heading(ui.painter(), line, "FADES (BEATS)", &look, m);
                chips(
                    ui,
                    "fi",
                    &[
                        (
                            "In −".to_owned(),
                            Op::FadeIn(-FADE_STEP),
                            false,
                            fade_in > 0.0,
                        ),
                        (beats_text(fade_in), Op::FadeIn(0.0), false, false),
                        ("In +".to_owned(), Op::FadeIn(FADE_STEP), false, true),
                    ],
                );
                chips(
                    ui,
                    "fo",
                    &[
                        (
                            "Out −".to_owned(),
                            Op::FadeOut(-FADE_STEP),
                            false,
                            fade_out > 0.0,
                        ),
                        (beats_text(fade_out), Op::FadeOut(0.0), false, false),
                        ("Out +".to_owned(), Op::FadeOut(FADE_STEP), false, true),
                    ],
                );
            }
            let line = row(ui, m.u(0.8));
            heading(ui.painter(), line, "CLIP", &look, m);
            chips(
                ui,
                "cl",
                &[
                    ("Mute".to_owned(), Op::Mute, muted, true),
                    ("Duplicate".to_owned(), Op::Duplicate, false, true),
                ],
            );
            chips(
                ui,
                "c2",
                &[
                    ("Split here".to_owned(), Op::Split, false, inside),
                    ("Delete".to_owned(), Op::Delete, false, true),
                ],
            );
        });

    let Some(op) = op else {
        return Out::default();
    };
    let mut delete = false;
    let edited = match op {
        Op::Delete => {
            delete = true;
            false
        }
        Op::Split => clips::lane_mut(app.song, r.channel, r.lane)
            .is_some_and(|lane| clips::slice(lane, r.id, playhead).is_some()),
        Op::Duplicate => {
            let grid = f64::from(per_bar * PPQ);
            let copies = clips::copy_clips(app.song, &[r], grid);
            if let (Some(&copy), Some(lane)) = (
                copies.first(),
                app.song
                    .channels
                    .get_mut(r.channel)
                    .and_then(|c| c.lanes.get_mut(r.lane)),
            ) {
                // The copy becomes the lane's current clip, so the editor follows it.
                lane.file.current_clip_id = copy.id;
            }
            !copies.is_empty()
        }
        op => clips::find_mut(app.song, r).is_some_and(|clip| apply(clip, op)),
    };
    Out { edited, delete }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(len: f64) -> Clip {
        let mut lane = crate::song::Lane::new(LaneKind::Audio);
        let clip = lane.add_clip(0, len);
        clip.clone()
    }

    #[test]
    fn length_reads_in_bars_then_beats() {
        assert_eq!(length_text(&clip(8.0), 4), "2 bars");
        assert_eq!(length_text(&clip(6.0), 4), "1.50 bars");
        assert_eq!(length_text(&clip(2.0), 4), "2 beats");
    }

    #[test]
    fn fades_step_and_stay_inside_the_clip() {
        let mut c = clip(4.0);
        assert!(apply(&mut c, Op::FadeIn(0.25)));
        assert_eq!(c.fades().0, 0.25);
        assert!(apply(&mut c, Op::FadeIn(-1.0)));
        assert_eq!(c.fades().0, 0.0);
        apply(&mut c, Op::FadeIn(0.25));
        assert!(apply(&mut c, Op::FadeOut(100.0)));
        // The fade out takes what the fade in leaves.
        assert_eq!(c.fades(), (0.25, 3.75));
    }

    #[test]
    fn mute_toggles() {
        let mut c = clip(4.0);
        apply(&mut c, Op::Mute);
        assert!(c.muted);
        apply(&mut c, Op::Mute);
        assert!(!c.muted);
    }
}
