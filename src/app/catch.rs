//! Catch (Honeydew's own): the app always listens to what is played live (touched keys, typed keys, MIDI), and the rail's
//! Catch tile turns the latest phrase on the current track into a clip, with no REC armed first. A pause of
//! [`PHRASE_GAP_S`] ends a phrase; the clip starts at the playhead's bar, or after the clip in the way, and the notes keep
//! their playing, as REC records them (no quantize).

use std::collections::HashMap;

use super::HoneydewApp;
use super::note_record::Key;
use crate::song::{Event, LaneKind, PPQ};
use crate::ui::views::SongEdit;

/// How long a played key is kept, in seconds.
const KEEP_S: f64 = 300.0;
/// At most this many keys are kept.
const MAX_KEPT: usize = 8192;
/// A pause this long (between one note's start and the next) ends a phrase, in seconds.
const PHRASE_GAP_S: f64 = 4.0;
/// The shortest caught note, in beats.
const MIN_BEATS: f64 = 1.0 / 16.0;

/// One live key, as played.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Played {
    at: f64,
    channel: usize,
    key: u8,
    /// The velocity in [0, 1] at a press, `None` at a release.
    velocity: Option<f32>,
}

/// A caught note, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Heard {
    pub start: f64,
    pub len: f64,
    pub key: u8,
    pub velocity: f32,
}

/// The keys played lately.
#[derive(Default)]
pub(super) struct Catch {
    played: Vec<Played>,
}

impl Catch {
    /// A live key at time `at` (seconds).
    pub(super) fn hear(&mut self, at: f64, key: Key) {
        let (channel, key, velocity) = key;
        self.played.push(Played {
            at,
            channel,
            key,
            velocity,
        });
        self.played.retain(|p| at - p.at <= KEEP_S);
        if self.played.len() > MAX_KEPT {
            let extra = self.played.len() - MAX_KEPT;
            self.played.drain(..extra);
        }
    }

    /// Something was played on `channel` lately.
    pub(super) fn waiting(&self, channel: usize) -> bool {
        (self.played.iter()).any(|p| p.channel == channel && p.velocity.is_some())
    }

    /// Forgets what was played on `channel`.
    pub(super) fn clear(&mut self, channel: usize) {
        self.played.retain(|p| p.channel != channel);
    }

    /// The latest phrase played on `channel` as notes in order of start, the ones still held ending at `now`.
    pub(super) fn phrase(&self, channel: usize, now: f64) -> Vec<Heard> {
        let mut open: HashMap<u8, (f64, f32)> = HashMap::new();
        let mut notes = Vec::new();
        let close = |notes: &mut Vec<Heard>, key: u8, (start, velocity): (f64, f32), end: f64| {
            notes.push(Heard {
                start,
                len: (end - start).max(0.0),
                key,
                velocity,
            });
        };
        for p in self.played.iter().filter(|p| p.channel == channel) {
            match p.velocity {
                Some(velocity) => {
                    if let Some(old) = open.insert(p.key, (p.at, velocity)) {
                        close(&mut notes, p.key, old, p.at);
                    }
                }
                None => {
                    if let Some(old) = open.remove(&p.key) {
                        close(&mut notes, p.key, old, p.at);
                    }
                }
            }
        }
        for (key, old) in open {
            close(&mut notes, key, old, now);
        }
        notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.key.cmp(&b.key)));
        // The latest phrase: back from the last note while the starts are no more than a pause apart.
        let mut first = notes.len();
        while first > 0
            && (first == notes.len() || notes[first].start - notes[first - 1].start <= PHRASE_GAP_S)
        {
            first -= 1;
        }
        notes.split_off(first)
    }
}

/// `notes` as clip events at `bpm`, the first note at the clip's start, and the clip's loop length in beats: the
/// whole bars (of `bar_beats` beats) the notes fill, at least one.
pub(super) fn events_of(notes: &[Heard], bpm: f64, bar_beats: f64) -> (Vec<Event>, f64) {
    let Some(first) = notes.first() else {
        return (Vec::new(), bar_beats);
    };
    let per_second = if bpm.is_finite() && bpm > 0.0 {
        bpm / 60.0
    } else {
        2.0
    };
    let mut end = 0.0_f64;
    let mut events: Vec<Event> = notes
        .iter()
        .map(|n| {
            let beat = (n.start - first.start) * per_second;
            let len = (n.len * per_second).max(MIN_BEATS);
            let pos = (beat * f64::from(PPQ)).round() as u32;
            end = end.max(f64::from(pos) / f64::from(PPQ) + len);
            Event::Note {
                pos,
                len_beats: len,
                key: n.key,
                velocity: (n.velocity.clamp(0.0, 1.0) * 255.0).round().max(1.0) as u8,
                pan: Event::DEFAULT_PAN,
                slide: false,
            }
        })
        .collect();
    events.sort_by_key(Event::pos);
    let bars = (end / bar_beats).ceil().max(1.0);
    (events, bars * bar_beats)
}

/// Where a clip of `len` ticks goes: at `want` (a bar start), or, if a clip of the lane (start, visible ticks) is in
/// the way, after the last of them, rounded up to a bar of `bar` ticks.
pub(super) fn free_start(clips: &[(u32, f64)], want: u32, len: u32, bar: u32) -> u32 {
    let (want_end, bar) = (f64::from(want) + f64::from(len), bar.max(1));
    let clear = clips.iter().all(|&(start, ticks)| {
        f64::from(start) + ticks <= f64::from(want) || f64::from(start) >= want_end
    });
    if clear {
        return want;
    }
    let end = clips
        .iter()
        .map(|&(start, ticks)| f64::from(start) + ticks)
        .fold(0.0, f64::max);
    (end / f64::from(bar)).ceil() as u32 * bar
}

impl HoneydewApp {
    /// The rail's Catch: the latest phrase played on the current track becomes a clip in its first notes lane.
    pub(super) fn catch_phrase(&mut self, tick: u64) {
        let channel = self.selected_channel;
        if channel == 0 {
            self.files.flash("Pick a track to catch on");
            return;
        }
        let notes = self.catcher.phrase(channel, self.now);
        if notes.is_empty() {
            self.files
                .flash("Nothing to catch yet: play something on this track");
            return;
        }
        let lane = (self.song.channels.get(channel))
            .and_then(|c| c.lanes.iter().position(|l| l.kind == LaneKind::Notes));
        let Some(lane) = lane else {
            self.files.flash("This track has no notes lane");
            return;
        };
        let bar_beats = f64::from(self.song.time_sig.bar_beats());
        let (events, beats) = events_of(&notes, self.song.tempo_bpm, bar_beats);
        let bar = self.song.time_sig.bar_beats() * PPQ;
        let want = u32::try_from(tick / u64::from(bar) * u64::from(bar)).unwrap_or(0);
        let lane_ref = &mut self.song.channels[channel].lanes[lane];
        let others: Vec<(u32, f64)> = (lane_ref.clips.iter())
            .map(|c| (c.start_tick, c.visible_ticks()))
            .collect();
        let start = free_start(&others, want, (beats * f64::from(PPQ)) as u32, bar);
        let count = events.len();
        lane_ref.add_clip(start, beats).events = events;
        self.catcher.clear(channel);
        self.song_edited(SongEdit::Final, tick);
        self.files.flash(&format!(
            "Caught {count} {}",
            if count == 1 { "note" } else { "notes" }
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(c: &mut Catch, at: f64, channel: usize, key: u8) {
        c.hear(at, (channel, key, Some(0.8)));
    }
    fn release(c: &mut Catch, at: f64, channel: usize, key: u8) {
        c.hear(at, (channel, key, None));
    }

    #[test]
    fn a_phrase_is_the_notes_since_the_last_pause_on_that_channel() {
        let mut c = Catch::default();
        press(&mut c, 0.0, 1, 60);
        release(&mut c, 0.5, 1, 60);
        // A pause, then the phrase.
        press(&mut c, 10.0, 1, 62);
        release(&mut c, 10.5, 1, 62);
        press(&mut c, 11.0, 1, 64);
        release(&mut c, 11.25, 1, 64);
        press(&mut c, 11.0, 2, 40);
        let notes = c.phrase(1, 12.0);
        let keys: Vec<u8> = notes.iter().map(|n| n.key).collect();
        assert_eq!(keys, [62, 64]);
        assert!((notes[0].len - 0.5).abs() < 1e-9 && (notes[1].len - 0.25).abs() < 1e-9);
        assert!(c.waiting(1) && c.waiting(2) && !c.waiting(3));
        c.clear(1);
        assert!(!c.waiting(1) && c.waiting(2));
        assert!(c.phrase(1, 12.0).is_empty());
    }

    #[test]
    fn a_held_key_ends_at_now_and_a_repeated_press_closes_the_old_note() {
        let mut c = Catch::default();
        press(&mut c, 1.0, 1, 60);
        press(&mut c, 2.0, 1, 60);
        let notes = c.phrase(1, 3.0);
        assert_eq!(notes.len(), 2);
        assert!((notes[0].len - 1.0).abs() < 1e-9 && (notes[1].len - 1.0).abs() < 1e-9);
    }

    #[test]
    fn old_keys_are_forgotten() {
        let mut c = Catch::default();
        press(&mut c, 0.0, 1, 60);
        press(&mut c, KEEP_S + 1.0, 1, 62);
        assert_eq!(c.phrase(1, KEEP_S + 2.0).len(), 1);
    }

    #[test]
    fn notes_become_events_at_the_tempo_in_whole_bars() {
        let notes = [
            Heard {
                start: 5.0,
                len: 0.5,
                key: 60,
                velocity: 0.8,
            },
            Heard {
                start: 6.0,
                len: 0.25,
                key: 64,
                velocity: 1.0,
            },
        ];
        // 120 BPM: two beats a second.
        let (events, beats) = events_of(&notes, 120.0, 4.0);
        assert_eq!(beats, 4.0);
        let Event::Note {
            pos,
            len_beats,
            velocity,
            ..
        } = events[0]
        else {
            panic!()
        };
        assert_eq!((pos, len_beats, velocity), (0, 1.0, 204));
        let Event::Note {
            pos,
            len_beats,
            velocity,
            ..
        } = events[1]
        else {
            panic!()
        };
        assert_eq!((pos, len_beats, velocity), (2 * PPQ, 0.5, 255));
        // A phrase of 5 beats takes two bars.
        let long = [
            Heard {
                start: 0.0,
                len: 0.5,
                key: 60,
                velocity: 0.5,
            },
            Heard {
                start: 2.0,
                len: 0.5,
                key: 62,
                velocity: 0.5,
            },
        ];
        assert_eq!(events_of(&long, 120.0, 4.0).1, 8.0);
        assert_eq!(events_of(&[], 120.0, 4.0), (Vec::new(), 4.0));
    }

    #[test]
    fn a_clip_goes_where_it_is_wanted_or_after_the_clip_in_the_way() {
        let bar = 4 * PPQ;
        let ticks = f64::from(bar);
        assert_eq!(free_start(&[], bar, bar, bar), bar);
        assert_eq!(free_start(&[(0, ticks)], bar, bar, bar), bar);
        assert_eq!(free_start(&[(bar, ticks)], bar, bar, bar), 2 * bar);
        assert_eq!(free_start(&[(0, 1.5 * ticks)], bar, bar, bar), 2 * bar);
    }
}
