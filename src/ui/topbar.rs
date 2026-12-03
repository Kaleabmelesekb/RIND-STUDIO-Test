//! Rind's top bar, the running app's own: the menu, the project's name, the transport tiles, the tempo, the time
//! signature and the position, the CPU load and the Arrange / Mixer tabs, across the window's top. The unit tests keep
//! the old layout (no bar, [`height`] is 0 there), so none of their pinned coordinates move.

use eframe::egui::{Align2, Color32, Id, Painter, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{IconId, draw_icon};
use crate::metrics::{FontSize, Metrics};
use crate::ui::views::{MenuTab, Nav, Overlay, View};
use crate::ui::{UiCtx, focus, tokens, widgets};

/// The bar's height, in U.
const BAR_U: f32 = 1.75;
/// A tile's side and a pill's height, in U; the radius of a tile.
const TILE_U: f32 = 1.3;
/// The most the project's name takes of the bar, in U.
const TITLE_MAX_U: f32 = 4.4;
const PLAY_W_U: f32 = 1.7;
/// The bar's width, in U, under which it drops what it can do without, the least needed last: the name (and its dot),
/// the metronome tile, the time signature, the loop tile. A phone held sideways is about 25 U across.
const DROP_NAME_U: f32 = 32.5;
const DROP_CLICK_U: f32 = 28.5;
const DROP_SIG_U: f32 = 25.5;
const DROP_LOOP_U: f32 = 22.5;
/// The play tile's green and the record's red, as in the design.
const PLAY_GREEN: Color32 = Color32::from_rgb(0x3F, 0xC9, 0x8A);
const REC_RED: Color32 = Color32::from_rgb(0xFF, 0x5B, 0x5B);
const WARN: Color32 = Color32::from_rgb(0xF2, 0xD1, 0x4B);

/// The bar's height: 1.75 U in the running app, none in the unit tests.
pub fn height(m: &Metrics) -> f32 {
    if tokens::styled() { m.u(BAR_U) } else { 0.0 }
}

/// The left rail's width, in U.
const RAIL_U: f32 = 1.75;

/// The rail's width: 1.75 U in the running app, none in the unit tests.
pub fn rail_width(m: &Metrics) -> f32 {
    if tokens::styled() { m.u(RAIL_U) } else { 0.0 }
}

/// What the rail shows.
pub struct RailInfo {
    pub keys: bool,
    pub rack_open: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Something was played on the current track that Catch can make a clip of.
    pub catch: bool,
}

/// What the rail's tiles were tapped for.
#[derive(Default)]
pub struct RailOut {
    pub rack: bool,
    pub add: bool,
    pub search: bool,
    pub keys: bool,
    pub undo: bool,
    pub redo: bool,
    pub catch: bool,
}

/// The left rail in `rail`: the rack, a new track, the keyboard, undo and redo, as tiles down the window's left side.
pub fn rail(ui: &mut Ui, rail: Rect, info: &RailInfo, cx: &UiCtx) -> RailOut {
    let mut out = RailOut::default();
    if rail.width() <= 0.0 {
        return out;
    }
    let (c, m) = (&cx.theme.colors, cx.m);
    let text = c.text.to_color32();
    let (panel, raised, accent) = (
        c.control_fill.to_color32(),
        c.module_fill.to_color32(),
        c.accent.to_color32(),
    );
    let painter = ui.painter().clone();
    painter.rect_filled(rail, 0.0, panel);
    painter.line_segment(
        [rail.right_top(), rail.right_bottom()],
        Stroke::new(1.0 / m.ppp(), Color32::from_white_alpha(16)),
    );
    let side = m.u(TILE_U);
    let gap = m.u(0.3);
    let mut y = rail.top() + m.u(0.4);
    let mut tile = |ui: &mut Ui, name: &'static str, on: bool, enabled: bool| {
        let rect = Rect::from_min_size(pos2(rail.center().x - side / 2.0, y), vec2(side, side));
        y = rect.bottom() + gap;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let r = focus::interact(ui, rect, Id::new(("rail", name)), sense);
        let fill = if on { c.menu_fill.to_color32() } else { raised };
        let fill = if enabled && widgets::hovered(ui, &r) {
            widgets::brighter(fill, 1.2)
        } else {
            fill
        };
        round(&painter, rect, fill, 0.28);
        crate::ui::tooltip::tip(ui, rect, name, None);
        (rect, r.clicked() && enabled)
    };
    let (rect, hit) = tile(ui, "Channel rack", info.rack_open, true);
    draw_icon(&painter, rect, IconId::Browser, text, 0.9, m);
    out.rack = hit;
    let (rect, hit) = tile(ui, "Add track", false, true);
    let arm = rect.width() * 0.27;
    let t = m.u(0.12);
    painter.rect_filled(
        Rect::from_center_size(rect.center(), vec2(2.0 * arm, t)),
        t / 2.0,
        accent,
    );
    painter.rect_filled(
        Rect::from_center_size(rect.center(), vec2(t, 2.0 * arm)),
        t / 2.0,
        accent,
    );
    out.add = hit;
    let (rect, hit) = tile(ui, "Go to track", false, true);
    draw_icon(&painter, rect, IconId::Search, text, 0.9, m);
    out.search = hit;
    let (rect, hit) = tile(ui, "Keyboard", info.keys, true);
    let ink = if info.keys { accent } else { text };
    draw_icon(&painter, rect, IconId::Piano, ink, 0.9, m);
    out.keys = hit;
    let (rect, hit) = tile(ui, "Catch what you just played", info.catch, true);
    let ring = rect.width() * 0.3;
    let t = m.u(0.1).max(1.5);
    let ink = if info.catch {
        accent
    } else {
        text.gamma_multiply(0.6)
    };
    painter.circle_stroke(rect.center(), ring, Stroke::new(t, ink));
    if info.catch {
        painter.circle_filled(rect.center(), ring * 0.55, accent);
    }
    out.catch = hit;
    let (rect, hit) = tile(ui, "Undo", false, info.can_undo);
    let dim = text.gamma_multiply(if info.can_undo { 1.0 } else { 0.3 });
    draw_icon(&painter, rect, IconId::Undo, dim, 0.9, m);
    out.undo = hit;
    let (rect, hit) = tile(ui, "Redo", false, info.can_redo);
    let dim = text.gamma_multiply(if info.can_redo { 1.0 } else { 0.3 });
    draw_icon(&painter, rect, IconId::Redo, dim, 0.9, m);
    out.redo = hit;
    out
}

/// What the bar shows.
pub struct Info<'a> {
    pub title: &'a str,
    pub bpm: String,
    /// Beats per bar (over 4).
    pub beats: u8,
    /// The playhead as `bar.beat.step`.
    pub position: String,
    /// The audio thread's smoothed load, 0 to 1.
    pub cpu: f32,
    /// The master's left and right levels on the meters' law, 0 to 1.
    pub level: [f32; 2],
    pub view: View,
    pub playing: bool,
    pub armed: bool,
    pub saved: bool,
    /// The song has a play loop.
    pub looping: bool,
    /// The metronome clicks.
    pub click: bool,
}

/// What was tapped.
#[derive(Default)]
pub struct Out {
    pub play: bool,
    pub arm: bool,
    pub rewind: bool,
    /// The loop tile was tapped.
    pub loop_toggle: bool,
    /// The metronome tile was tapped.
    pub click_toggle: bool,
    /// The CPU pill was tapped: the Performance block of PROJECT.
    pub performance: bool,
    /// The position pill was tapped: bars and beats, or minutes and seconds.
    pub position_toggle: bool,
    pub nav: Option<Nav>,
}

/// `PPQ` ticks to `bar.beat.step`, 1-based, in a `beats` beats bar with `steps` steps a beat.
pub fn position_text(tick: u64, beats: u8, steps: u8) -> String {
    let ppq = u64::from(crate::song::PPQ);
    let (beats, steps) = (u64::from(beats.max(1)), u64::from(steps.max(1)));
    let beat = tick / ppq;
    let step = (tick % ppq) * steps / ppq;
    format!("{:03}.{}.{}", beat / beats + 1, beat % beats + 1, step + 1)
}

/// `tick` as `m:ss.d` at a steady `bpm`: the song's own tempo, which a tempo automation moves, so it reads as an
/// estimate then. A tempo that is none (not finite, or ≤ 0) reads `0:00.0`.
pub fn time_text(tick: u64, bpm: f64) -> String {
    let beats = tick as f64 / f64::from(crate::song::PPQ);
    let tenths = if bpm.is_finite() && bpm > 0.0 {
        (beats * 60.0 / bpm * 10.0).round() as u64
    } else {
        0
    };
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

fn text_width(painter: &Painter, text: &str, font: &eframe::egui::FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// A rounded fill; the radius is a fraction of the shorter side, 0.5 being a pill.
fn round(painter: &Painter, rect: Rect, fill: Color32, k: f32) {
    let radius = crate::ui::tokens::soften(rect.width().min(rect.height()) * k);
    crate::ui::tokens::face(painter, rect, radius, fill);
}

/// Draws the bar in `bar` (the window's top) and returns what was tapped.
pub fn show(ui: &mut Ui, bar: Rect, info: &Info, cx: &UiCtx) -> Out {
    let mut out = Out::default();
    if bar.height() <= 0.0 {
        return out;
    }
    let (c, m) = (&cx.theme.colors, cx.m);
    let text = c.text.to_color32();
    let dim = text.gamma_multiply(0.62);
    let (panel, raised, picked, accent) = (
        c.control_fill.to_color32(),
        c.module_fill.to_color32(),
        c.menu_fill.to_color32(),
        c.accent.to_color32(),
    );
    let ink_on_accent = c.background.to_color32();
    let painter = ui.painter().clone();
    painter.rect_filled(bar, 0.0, panel);
    painter.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0 / m.ppp(), Color32::from_white_alpha(16)),
    );
    let side = m.u(TILE_U);
    let cy = bar.center().y;
    let gap = m.u(0.32);
    let font = m.font_id(FontSize::Pt12);
    let small = m.font_id(FontSize::Pt10);
    let tile_at = |x: f32, w: f32| Rect::from_min_size(pos2(x, cy - side / 2.0), vec2(w, side));
    let hover = |ui: &Ui, r: &eframe::egui::Response, fill: Color32| {
        if widgets::hovered(ui, r) {
            widgets::brighter(fill, 1.2)
        } else {
            fill
        }
    };

    // Left: the menu, the project.
    let mut x = bar.left() + m.u(0.4);
    let menu = tile_at(x, side);
    let r = focus::interact(ui, menu, Id::new("top menu"), Sense::click());
    round(&painter, menu, hover(ui, &r, accent), 0.28);
    draw_icon(&painter, menu, IconId::Menu, ink_on_accent, 0.9, m);
    if r.clicked() {
        out.nav = Some(Nav::Toggle(Overlay::MainMenu(MenuTab::Songs)));
    }
    x = menu.right() + gap * 1.4;
    if bar.width() >= m.u(DROP_NAME_U) {
        let title = if info.title.is_empty() {
            "Untitled"
        } else {
            info.title
        };
        // A long name is cut short (its middle goes), so the bar keeps room for the meters.
        let wide = text_width(&painter, title, &font).min(m.u(TITLE_MAX_U));
        let name = Rect::from_min_size(pos2(x, cy - side / 2.0), vec2(wide, side));
        widgets::truncated(
            &painter,
            name,
            Align2::LEFT_CENTER,
            title,
            font.clone(),
            text,
            5,
        );
        // A dot after the name: green while saved, the accent with changes.
        let dot = pos2(name.right() + m.u(0.45), cy);
        painter.circle_filled(dot, m.u(0.12), if info.saved { PLAY_GREEN } else { accent });
        x = dot.x + m.u(0.12) + gap * 2.0;
    }

    // The transport: rewind, play, record.
    let rewind = tile_at(x, side);
    let r = focus::interact(ui, rewind, Id::new("top rewind"), Sense::click());
    round(&painter, rewind, hover(ui, &r, raised), 0.28);
    draw_icon(&painter, rewind, IconId::Rewind, text, 0.9, m);
    out.rewind = r.clicked();
    x = rewind.right() + gap;
    let play = tile_at(x, m.u(PLAY_W_U));
    let r = focus::interact(ui, play, Id::new("top play"), Sense::click());
    let play_fill = if info.playing { accent } else { PLAY_GREEN };
    round(&painter, play, hover(ui, &r, play_fill), 0.28);
    let icon = if info.playing {
        IconId::Stop
    } else {
        IconId::Play
    };
    draw_icon(&painter, play, icon, ink_on_accent, 0.9, m);
    out.play = r.clicked();
    x = play.right() + gap;
    let rec = tile_at(x, side);
    let r = focus::interact(ui, rec, Id::new("top rec"), Sense::click());
    round(&painter, rec, hover(ui, &r, raised), 0.28);
    let ink = if info.armed { REC_RED } else { text };
    draw_icon(&painter, rec, IconId::Record, ink, 0.9, m);
    out.arm = r.clicked();
    x = rec.right() + gap;
    if bar.width() >= m.u(DROP_LOOP_U) {
        let looped = tile_at(x, side);
        let r = focus::interact(ui, looped, Id::new("top loop"), Sense::click());
        let fill = if info.looping { accent } else { raised };
        round(&painter, looped, hover(ui, &r, fill), 0.28);
        let ink = if info.looping { ink_on_accent } else { text };
        draw_icon(&painter, looped, IconId::Loop, ink, 0.9, m);
        crate::ui::tooltip::tip(ui, looped, "Loop four bars from the playhead", None);
        out.loop_toggle = r.clicked();
        x = looped.right() + gap;
    }
    if bar.width() >= m.u(DROP_CLICK_U) {
        let click = tile_at(x, side);
        let r = focus::interact(ui, click, Id::new("top click"), Sense::click());
        let fill = if info.click { accent } else { raised };
        round(&painter, click, hover(ui, &r, fill), 0.28);
        let ink = if info.click { ink_on_accent } else { text };
        draw_icon(&painter, click, IconId::TempoTap, ink, 0.9, m);
        crate::ui::tooltip::tip(ui, click, "Metronome", None);
        out.click_toggle = r.clicked();
        x = click.right() + gap * 1.4;
    }

    // The readouts: tempo (a tap edits it), time signature, position.
    let bpm = format!("{} BPM", info.bpm);
    let sig = format!("{}/4", info.beats);
    let pad = m.u(0.32);
    for (name, label, tap) in [
        ("top bpm", bpm, true),
        ("top sig", sig, false),
        ("top pos", info.position.clone(), false),
    ] {
        if name == "top sig" && bar.width() < m.u(DROP_SIG_U) {
            continue;
        }
        let w = text_width(&painter, &label, &font) + 2.0 * pad;
        let pill = tile_at(x, w);
        let r = focus::interact(ui, pill, Id::new(name), Sense::click());
        let fill = if tap || name == "top pos" {
            hover(ui, &r, raised)
        } else {
            raised
        };
        round(&painter, pill, fill, 0.3);
        painter.text(
            pill.center(),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            text,
        );
        if tap && r.clicked() {
            out.nav = Some(Nav::Toggle(Overlay::TempoEditor));
        }
        if name == "top pos" {
            let r = r.on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
            crate::ui::tooltip::tip(ui, pill, "Position: tap for bars or time", None);
            out.position_toggle = r.clicked();
        }
        x = pill.right() + gap;
    }

    // Right: the tabs, then the CPU.
    let tabs = [("Arrange", false), ("Mixer", true)];
    let tab_w = m.u(3.0);
    let seg_pad = m.u(0.1);
    let seg_w = tab_w * tabs.len() as f32 + 2.0 * seg_pad;
    let seg_h = side;
    let seg = Rect::from_min_size(
        pos2(bar.right() - m.u(0.4) - seg_w, cy - seg_h / 2.0),
        vec2(seg_w, seg_h),
    );
    round(&painter, seg, raised, 0.3);
    for (i, (label, mixer)) in tabs.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(seg.left() + seg_pad + i as f32 * tab_w, seg.top() + seg_pad),
            vec2(tab_w, seg_h - 2.0 * seg_pad),
        );
        let on = (info.view == View::Mixer) == mixer;
        let r = focus::interact(ui, cell, Id::new(("top tab", label)), Sense::click());
        if on {
            round(&painter, cell, picked, 0.28);
        } else if widgets::hovered(ui, &r) {
            round(&painter, cell, picked.gamma_multiply(0.5), 0.28);
        }
        let ink = if on { text } else { dim };
        painter.text(
            cell.center(),
            Align2::CENTER_CENTER,
            label,
            font.clone(),
            ink,
        );
        if r.clicked() && !on {
            // The Mixer button toggles the mixer: either tab goes to the other view.
            out.nav = Some(Nav::Show(View::Mixer));
        }
    }
    let cpu_text = format!("{:.0}%", (info.cpu * 100.0).clamp(0.0, 999.0));
    // The "CPU" label goes first when the bar is tight.
    let number = text_width(&painter, &cpu_text, &font);
    let (full, compact) = (m.u(1.5) + number + m.u(0.45), number + m.u(0.9));
    let place = |w: f32| {
        Rect::from_min_size(
            pos2(seg.left() - gap * 1.5 - w, cy - side / 2.0),
            vec2(w, side),
        )
    };
    // The master's level rides at the pill's left when the bar has room: two thin bars, one a channel.
    let level_w = m.u(1.25);
    let (labelled, with_level) = [(true, true), (false, true), (true, false), (false, false)]
        .into_iter()
        .find(|&(label, level)| {
            let w = if label { full } else { compact } + if level { level_w } else { 0.0 };
            place(w).left() > x
        })
        .unwrap_or((false, false));
    let width = if labelled { full } else { compact } + if with_level { level_w } else { 0.0 };
    let cpu = place(width);
    if cpu.left() > x {
        let r = focus::interact(ui, cpu, Id::new("top cpu"), Sense::click());
        round(&painter, cpu, hover(ui, &r, raised), 0.3);
        crate::ui::tooltip::tip(
            ui,
            cpu,
            "CPU and master level; tap for the performance monitor",
            None,
        );
        out.performance = r.clicked();
        let (mut l, r) = (cpu.left() + m.u(0.45), cpu.right() - m.u(0.45));
        if with_level {
            let inner = Rect::from_min_size(
                pos2(l, cpu.top() + m.u(0.45)),
                vec2(level_w - m.u(0.4), cpu.height() - m.u(0.9)),
            );
            let bar_h = (inner.height() - m.u(0.15)) / 2.0;
            for (i, v) in info.level.into_iter().enumerate() {
                let top = inner.top() + i as f32 * (bar_h + m.u(0.15));
                let track =
                    Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), bar_h));
                painter.rect_filled(track, bar_h / 2.0, c.background.to_color32());
                let v = v.clamp(0.0, 1.0);
                // Green to 0.7, amber to 0.9, red above: each slice up to the level.
                for (from, to, color) in [
                    (0.0, 0.7, PLAY_GREEN),
                    (0.7, 0.9, WARN),
                    (0.9, 1.0, REC_RED),
                ] {
                    if v > from {
                        let (a, b) = (
                            track.left() + track.width() * from,
                            track.left() + track.width() * v.min(to),
                        );
                        let slice = Rect::from_x_y_ranges(a..=b, track.y_range());
                        painter.rect_filled(
                            slice,
                            if from == 0.0 { bar_h / 2.0 } else { 0.0 },
                            color,
                        );
                    }
                }
            }
            l += level_w;
        }
        if labelled {
            painter.text(pos2(l, cy), Align2::LEFT_CENTER, "CPU", small, dim);
        }
        painter.text(pos2(r, cy), Align2::RIGHT_CENTER, cpu_text, font, text);
        // A thin meter along the pill's bottom edge.
        let track = Rect::from_x_y_ranges(l..=r, cpu.bottom() - m.u(0.2)..=cpu.bottom() - m.u(0.1));
        painter.rect_filled(track, m.u(0.05), c.background.to_color32());
        let load = info.cpu.clamp(0.0, 1.0);
        let color = if load > 0.7 {
            REC_RED
        } else if load > 0.4 {
            WARN
        } else {
            PLAY_GREEN
        };
        let fill = track.with_max_x(track.left() + track.width() * load);
        painter.rect_filled(fill, m.u(0.05), color);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_minutes_seconds_and_tenths_at_the_tempo() {
        let ppq = u64::from(crate::song::PPQ);
        assert_eq!(time_text(0, 120.0), "0:00.0");
        // 120 BPM: a beat is half a second.
        assert_eq!(time_text(ppq, 120.0), "0:00.5");
        assert_eq!(time_text(4 * ppq, 120.0), "0:02.0");
        assert_eq!(time_text(130 * ppq, 120.0), "1:05.0");
        assert_eq!(time_text(ppq, 60.0), "0:01.0");
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(time_text(ppq, bad), "0:00.0");
        }
    }

    #[test]
    fn the_position_counts_bars_beats_and_steps_from_one() {
        let ppq = u64::from(crate::song::PPQ);
        assert_eq!(position_text(0, 4, 4), "001.1.1");
        assert_eq!(position_text(ppq, 4, 4), "001.2.1");
        assert_eq!(position_text(4 * ppq + ppq / 2, 4, 4), "002.1.3");
        assert_eq!(position_text(16 * ppq, 3, 4), "006.2.1");
    }
}
