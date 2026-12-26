//! Wavetable: a polyphonic synth that scans through four morphing wavetables, with up to seven detuned,
//! panned unison readers per note, a triangle LFO on the table position and an ADSR amplitude envelope.
//!
//! The tables are not stored: each of the four is made from harmonic-spectrum formulas the first time an
//! instrument is built (never on the audio thread) and turned into samples with an inverse FFT. Level `k` of a
//! table keeps only the first `512 >> k` harmonics of every frame, and a note reads the first level whose top
//! harmonic stays under half the sample rate, so the oscillator does not alias.
//!
//! The table construction and the band-limited scanning oscillator are adapted from the Wavetable instrument of
//! LoopCraft (<https://github.com/storytold/loopcraft>, dual MIT / Apache-2.0); see `THIRD_PARTY_NOTICES.md`.
//! References: Fourier series of the standard waveforms and table-lookup oscillators, Dodge & Jerse, "Computer
//! Music", ch. 4; J. O. Smith, "Physical Audio Signal Processing" (interpolated table lookup).

use std::f32::consts::PI;
use std::sync::OnceLock;

use crate::ProcessContext;
use crate::instrument::Instrument;

/// Waves per table.
pub const FRAMES: usize = 32;
/// Tables: Basic (sine, triangle, saw, square), Pulse, Formant and Harmonics.
pub const TABLES: usize = 4;
/// The number of parameters, Enable (p0) included.
pub const PARAMETERS: usize = 13;
pub const P_TABLE: usize = 1;
pub const P_POSITION: usize = 2;
pub const P_UNISON: usize = 3;
pub const P_DETUNE: usize = 4;
pub const P_SPREAD: usize = 5;
pub const P_LFO_RATE: usize = 6;
pub const P_LFO_DEPTH: usize = 7;
pub const P_ATTACK: usize = 8;
pub const P_DECAY: usize = 9;
pub const P_SUSTAIN: usize = 10;
pub const P_RELEASE: usize = 11;
pub const P_LEVEL: usize = 12;

const TOP: usize = 512;
const LEVELS: usize = 10;
const MAX_LEN: usize = 2048;
pub const MAX_UNISON: usize = 7;
const MAX_VOICES: usize = 16;
/// Detune of the outermost unison readers at full Detune, as a fraction of the frequency.
const DETUNE: f32 = 0.02;
/// The most a pitch bend can raise a note (+2 semitones), for the level choice.
const MAX_BEND: f32 = 1.1225;

// ---- the laws the parameter table shows ----

/// Table `v` selects: a menu of [`TABLES`] items.
pub fn table_index(v: f32) -> usize {
    ((v.clamp(0.0, 1.0) * (TABLES - 1) as f32).round() as usize).min(TABLES - 1)
}

/// Unison readers for Unison `v`: 1 to 7.
pub fn unison_count(v: f32) -> usize {
    1 + (v.clamp(0.0, 1.0) * (MAX_UNISON - 1) as f32).round() as usize
}

/// Envelope stage time in seconds for Attack, Decay and Release `v`.
pub fn stage_seconds(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    0.002 + 4.998 * v * v
}

/// The LFO rate in Hz for LFO Rate `v`: 0.05 to 20, exponential.
pub fn lfo_hz(v: f32) -> f32 {
    0.05 * 400.0f32.powf(v.clamp(0.0, 1.0))
}

fn level_gain(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * 2.0
}

// ---- tables ----

/// One band-limited copy of a table: [`FRAMES`] waves of `len` samples (a power of two).
struct Level {
    len: usize,
    data: Vec<f32>,
}

/// Cosine and sine amplitude of harmonic `h` in the frame at `at` (0..1) of `table`.
fn partial(table: usize, at: f32, h: usize) -> (f32, f32) {
    let n = h as f32;
    let odd = h % 2 == 1;
    let alternate = |k: usize| if k.is_multiple_of(2) { 1.0 } else { -1.0 };
    match table {
        // Sine, triangle, saw, square: a blend of two neighbouring series.
        0 => {
            let shape = |s: usize| match s {
                0 if h == 1 => 1.0,
                1 if odd => 8.0 / (PI * PI) * alternate((h - 1) / 2) / (n * n),
                2 => 2.0 / PI * alternate(h + 1) / n,
                3 if odd => 4.0 / (PI * n),
                _ => 0.0,
            };
            let t = at * 3.0;
            let i = (t as usize).min(2);
            (0.0, shape(i) + (shape(i + 1) - shape(i)) * (t - i as f32))
        }
        // A pulse narrowing from a square to a twentieth of the period.
        1 => (4.0 / (PI * n) * (PI * n * (0.5 - 0.45 * at)).sin(), 0.0),
        // A saw-like spectrum with one resonance climbing through it.
        2 => {
            let centre = 1.0 + 23.0 * at;
            let x = (n - centre) / (1.5 + centre * 0.15);
            (0.0, (0.25 + 1.5 * (-x * x).exp()) / n)
        }
        // The harmonic series one partial at a time, over a quiet fundamental.
        _ => (
            0.0,
            (1.0 - (n - (1.0 + 15.0 * at)).abs()).max(0.0) + if h == 1 { 0.25 } else { 0.0 },
        ),
    }
}

/// In-place inverse FFT without the 1/n scale; the length must be a power of two.
fn inverse_fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if !n.is_power_of_two() || im.len() != n {
        return;
    }
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut span = 2;
    while span <= n {
        let (ws, wc) = (std::f64::consts::TAU / span as f64).sin_cos();
        for start in (0..n).step_by(span) {
            let (mut cr, mut ci) = (1.0f64, 0.0f64);
            for k in 0..span / 2 {
                let (a, b) = (start + k, start + k + span / 2);
                let (xr, xi) = (
                    re[b] * cr as f32 - im[b] * ci as f32,
                    re[b] * ci as f32 + im[b] * cr as f32,
                );
                (re[b], im[b]) = (re[a] - xr, im[a] - xi);
                re[a] += xr;
                im[a] += xi;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        span <<= 1;
    }
}

fn build(table: usize) -> Vec<Level> {
    let mut levels: Vec<Level> = (0..LEVELS)
        .map(|k| {
            let len = (8 * (TOP >> k)).clamp(64, MAX_LEN);
            Level {
                len,
                data: Vec::with_capacity(len * FRAMES),
            }
        })
        .collect();
    let (mut re, mut im) = (vec![0.0f32; MAX_LEN], vec![0.0f32; MAX_LEN]);
    let mut spectrum = [(0.0f32, 0.0f32); TOP + 1];
    for frame in 0..FRAMES {
        for (h, s) in spectrum.iter_mut().enumerate().skip(1) {
            *s = partial(table, frame as f32 / (FRAMES - 1) as f32, h);
        }
        // Every level of a frame is scaled alike, by the peak of its fullest version.
        let mut scale = 1.0;
        for (k, level) in levels.iter_mut().enumerate() {
            let len = level.len;
            let (re, im) = (&mut re[..len], &mut im[..len]);
            re.fill(0.0);
            im.fill(0.0);
            for (h, (cos, sin)) in spectrum.iter().enumerate().skip(1).take(TOP >> k) {
                if h >= len / 2 {
                    break;
                }
                (re[h], im[h]) = (cos / 2.0, -sin / 2.0);
                (re[len - h], im[len - h]) = (cos / 2.0, sin / 2.0);
            }
            inverse_fft(re, im);
            if k == 0 {
                scale = 1.0 / re.iter().fold(1e-6f32, |m, x| m.max(x.abs()));
            }
            level.data.extend(re.iter().map(|x| x * scale));
        }
    }
    levels
}

fn bank() -> &'static Vec<Vec<Level>> {
    static BANK: OnceLock<Vec<Vec<Level>>> = OnceLock::new();
    BANK.get_or_init(|| (0..TABLES).map(build).collect())
}

/// The level index of a table whose harmonics all fit under Nyquist at `inc` (frequency / sample rate).
fn level_for(inc: f32) -> usize {
    (0..LEVELS)
        .find(|k| (TOP >> k) as f32 * inc <= 0.5)
        .unwrap_or(LEVELS - 1)
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// Constant-power pan gains for `pan` in -1 (left) ..= 1 (right).
fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
    (a.cos(), a.sin())
}

// ---- voices ----

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
struct Voice {
    key: u8,
    stage: Stage,
    held: bool,
    age: u64,
    env: f32,
    release_rate: f32,
    gain: f32,
    note_pan: f32,
    /// The note's frequency / sample rate.
    inc: f32,
    count: usize,
    level: usize,
    phase: [f32; MAX_UNISON],
    offset: [f32; MAX_UNISON],
    lfo: f32,
}

impl Voice {
    const IDLE: Voice = Voice {
        key: 0,
        stage: Stage::Idle,
        held: false,
        age: 0,
        env: 0.0,
        release_rate: 0.0,
        gain: 0.0,
        note_pan: 0.0,
        inc: 0.0,
        count: 1,
        level: 0,
        phase: [0.0; MAX_UNISON],
        offset: [0.0; MAX_UNISON],
        lfo: 0.25,
    };
}

pub struct Wavetable {
    sample_rate: f32,
    params: [f32; PARAMETERS],
    voices: [Voice; MAX_VOICES],
    clock: u64,
    bend: f32,
}

impl Wavetable {
    /// Builds the instrument. The wavetables are made here, on the calling (app) thread, the first time.
    pub fn new(sample_rate: f32) -> Self {
        let _ = bank();
        let mut params = [0.0; PARAMETERS];
        params[0] = 1.0;
        params[P_POSITION] = 0.0;
        params[P_UNISON] = 0.5;
        params[P_DETUNE] = 0.3;
        params[P_SPREAD] = 0.5;
        params[P_LFO_RATE] = 0.35;
        params[P_LFO_DEPTH] = 0.0;
        params[P_ATTACK] = 0.02;
        params[P_DECAY] = 0.3;
        params[P_SUSTAIN] = 0.8;
        params[P_RELEASE] = 0.25;
        params[P_LEVEL] = 0.75;
        Self {
            sample_rate: sample_rate.max(8000.0),
            params,
            voices: [Voice::IDLE; MAX_VOICES],
            clock: 0,
            bend: 1.0,
        }
    }

    fn detune(&self) -> f32 {
        self.params[P_DETUNE] * DETUNE
    }

    fn pick_voice(&self, key: u8) -> usize {
        if let Some(i) = self
            .voices
            .iter()
            .position(|v| v.stage != Stage::Idle && v.key == key)
        {
            return i;
        }
        if let Some(i) = self.voices.iter().position(|v| v.stage == Stage::Idle) {
            return i;
        }
        // Steal the oldest released voice, else the oldest.
        let oldest = |only_released: bool| {
            self.voices
                .iter()
                .enumerate()
                .filter(|(_, v)| !only_released || v.stage == Stage::Release)
                .min_by_key(|(_, v)| v.age)
                .map(|(i, _)| i)
        };
        oldest(true).or_else(|| oldest(false)).unwrap_or(0)
    }

    fn start_release(&mut self, i: usize) {
        let release = stage_seconds(self.params[P_RELEASE]) * self.sample_rate;
        let v = &mut self.voices[i];
        v.stage = Stage::Release;
        v.release_rate = v.env.max(1e-4) / release.max(1.0);
    }
}

impl Instrument for Wavetable {
    fn set_parameter(&mut self, index: usize, value: f32) {
        if index < PARAMETERS {
            self.params[index] = value.clamp(0.0, 1.0);
        }
    }

    fn note_on(&mut self, key: u8, velocity: f32, pan: f32) {
        let i = self.pick_voice(key);
        self.clock += 1;
        let count = unison_count(self.params[P_UNISON]);
        let inc =
            (440.0 * 2f32.powf((f32::from(key) - 69.0) / 12.0) / self.sample_rate).clamp(1e-5, 0.5);
        let mut v = Voice::IDLE;
        v.key = key;
        v.stage = Stage::Attack;
        v.held = true;
        v.age = self.clock;
        v.gain = velocity.clamp(0.0, 1.0).sqrt();
        v.note_pan = ((pan * 255.0 - 127.0) / 127.0).clamp(-1.0, 1.0);
        v.inc = inc;
        v.count = count;
        for u in 0..count {
            v.offset[u] = if count > 1 {
                u as f32 / (count - 1) as f32 * 2.0 - 1.0
            } else {
                0.0
            };
            v.phase[u] = (u as f32 * 0.137).fract();
        }
        v.level = level_for(inc * (1.0 + self.detune()) * MAX_BEND);
        self.voices[i] = v;
    }

    fn note_off(&mut self, key: u8) {
        for i in 0..MAX_VOICES {
            let v = &mut self.voices[i];
            if v.held && v.key == key && v.stage != Stage::Idle {
                v.held = false;
                self.start_release(i);
            }
        }
    }

    fn all_notes_off(&mut self) {
        for i in 0..MAX_VOICES {
            if self.voices[i].held && self.voices[i].stage != Stage::Idle {
                self.voices[i].held = false;
                self.start_release(i);
            }
        }
    }

    fn reset(&mut self) {
        self.voices = [Voice::IDLE; MAX_VOICES];
        self.bend = 1.0;
    }

    fn set_controller(&mut self, index: usize, value: f32) {
        if index == 4 {
            self.bend = 2f32.powf((4.0 * value.clamp(0.0, 1.0) - 2.0) / 12.0);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], context: ProcessContext) {
        let sr = if context.sample_rate > 0.0 {
            context.sample_rate
        } else {
            self.sample_rate
        };
        let p = self.params;
        let table = table_index(p[P_TABLE]);
        let Some(levels) = bank().get(table) else {
            return;
        };
        let detune = self.detune();
        let spread = p[P_SPREAD];
        let amp = level_gain(p[P_LEVEL]) * 0.35 * std::f32::consts::SQRT_2;
        let lfo_inc = lfo_hz(p[P_LFO_RATE]) / sr;
        let depth = p[P_LFO_DEPTH];
        let attack_rate = 1.0 / (stage_seconds(p[P_ATTACK]) * sr).max(1.0);
        let decay_rate = (1.0 - p[P_SUSTAIN]).max(0.0) / (stage_seconds(p[P_DECAY]) * sr).max(1.0);
        let sustain = p[P_SUSTAIN];
        let bend = self.bend;
        let frames = left.len().min(right.len());
        for v in self.voices.iter_mut().filter(|v| v.stage != Stage::Idle) {
            let k = level_for(v.inc * (1.0 + detune) * bend).clamp(0, LEVELS - 1);
            v.level = k;
            let level = &levels[k];
            let len = level.len;
            let norm = 1.0 / (v.count as f32).sqrt();
            let mut gains = [(0.0f32, 0.0f32); MAX_UNISON];
            for (gain, offset) in gains.iter_mut().zip(v.offset).take(v.count) {
                let (l, r) = pan_gains(v.note_pan + offset * spread);
                *gain = (l * norm * amp * v.gain, r * norm * amp * v.gain);
            }
            let incs: [f32; MAX_UNISON] =
                std::array::from_fn(|u| (v.inc * (1.0 + v.offset[u] * detune) * bend).min(0.5));
            for n in 0..frames {
                match v.stage {
                    Stage::Attack => {
                        v.env += attack_rate;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = Stage::Decay;
                        }
                    }
                    Stage::Decay => {
                        v.env -= decay_rate;
                        if v.env <= sustain {
                            v.env = sustain;
                            v.stage = Stage::Sustain;
                        }
                    }
                    Stage::Sustain => {}
                    Stage::Release => {
                        v.env -= v.release_rate;
                        if v.env <= 0.0 {
                            v.env = 0.0;
                            v.stage = Stage::Idle;
                            break;
                        }
                    }
                    Stage::Idle => break,
                }
                v.lfo = fract(v.lfo + lfo_inc);
                let sweep = 1.0 - 4.0 * (v.lfo - 0.5).abs();
                let scan =
                    (p[P_POSITION] + depth * sweep * 0.5).clamp(0.0, 1.0) * (FRAMES - 1) as f32;
                let frame = (scan as usize).min(FRAMES - 2);
                let blend = scan - frame as f32;
                let (a, b) = level.data[frame * len..(frame + 2) * len].split_at(len);
                let (mut l, mut r) = (0.0f32, 0.0f32);
                for u in 0..v.count {
                    let x = v.phase[u] * len as f32;
                    let whole = x as usize;
                    let i = whole & (len - 1);
                    let j = (i + 1) & (len - 1);
                    let t = x - whole as f32;
                    let lower = a[i] + (a[j] - a[i]) * t;
                    let upper = b[i] + (b[j] - b[i]) * t;
                    let s = lower + (upper - lower) * blend;
                    l += s * gains[u].0;
                    r += s * gains[u].1;
                    v.phase[u] = fract(v.phase[u] + incs[u]);
                }
                left[n] += l * v.env;
                right[n] += r * v.env;
            }
        }
    }

    fn set_tempo_bpm(&mut self, _bpm: f32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> ProcessContext {
        ProcessContext {
            sample_rate: 48_000.0,
            tempo_bpm: 120.0,
            start_beat: 0.0,
            playing: true,
        }
    }

    fn render(w: &mut Wavetable, blocks: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for _ in 0..blocks {
            let (mut bl, mut br) = (vec![0.0; 256], vec![0.0; 256]);
            w.process(&mut bl, &mut br, context());
            l.extend(bl);
            r.extend(br);
        }
        (l, r)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn silent_without_notes() {
        let mut w = Wavetable::new(48_000.0);
        let (l, r) = render(&mut w, 4);
        assert!(l.iter().chain(&r).all(|s| *s == 0.0));
    }

    #[test]
    fn a_note_sounds_stays_finite_and_in_range() {
        for table in 0..TABLES {
            let mut w = Wavetable::new(48_000.0);
            w.set_parameter(P_TABLE, table as f32 / (TABLES - 1) as f32);
            w.set_parameter(P_UNISON, 1.0);
            w.note_on(60, 1.0, 127.0 / 255.0);
            w.note_on(96, 1.0, 0.5);
            let (l, r) = render(&mut w, 40);
            assert!(
                l.iter().chain(&r).all(|s| s.is_finite() && s.abs() < 2.0),
                "table {table}"
            );
            assert!(rms(&l[2000..]) > 0.01, "table {table} is silent");
        }
    }

    #[test]
    fn position_changes_the_sound() {
        let mut a = Wavetable::new(48_000.0);
        let mut b = Wavetable::new(48_000.0);
        a.set_parameter(P_POSITION, 0.0);
        b.set_parameter(P_POSITION, 1.0);
        a.set_parameter(P_UNISON, 0.0);
        b.set_parameter(P_UNISON, 0.0);
        a.note_on(48, 1.0, 0.5);
        b.note_on(48, 1.0, 0.5);
        let (la, _) = render(&mut a, 20);
        let (lb, _) = render(&mut b, 20);
        let diff: f32 = la.iter().zip(&lb).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0);
    }

    #[test]
    fn release_ends_the_voice() {
        let mut w = Wavetable::new(48_000.0);
        w.set_parameter(P_RELEASE, 0.0);
        w.note_on(60, 1.0, 0.5);
        render(&mut w, 10);
        w.note_off(60);
        let (l, _) = render(&mut w, 8);
        assert!(l[l.len() - 1].abs() < 1e-6);
        assert!(w.voices.iter().all(|v| v.stage == Stage::Idle));
    }

    #[test]
    fn reset_silences_at_once() {
        let mut w = Wavetable::new(48_000.0);
        w.note_on(60, 1.0, 0.5);
        render(&mut w, 4);
        w.reset();
        let (l, r) = render(&mut w, 2);
        assert!(l.iter().chain(&r).all(|s| *s == 0.0));
    }

    #[test]
    fn many_notes_steal_voices_without_panicking() {
        let mut w = Wavetable::new(48_000.0);
        for k in 20..80 {
            w.note_on(k, 0.8, 0.5);
        }
        let (l, _) = render(&mut w, 4);
        assert!(l.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn laws_are_monotonic_and_bounded() {
        assert_eq!(table_index(0.0), 0);
        assert_eq!(table_index(1.0), TABLES - 1);
        assert_eq!(unison_count(0.0), 1);
        assert_eq!(unison_count(1.0), MAX_UNISON);
        assert!(stage_seconds(0.0) < stage_seconds(1.0));
        assert!((lfo_hz(0.0) - 0.05).abs() < 1e-4 && (lfo_hz(1.0) - 20.0).abs() < 1e-2);
    }
}
