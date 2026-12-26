//! Wavetable: the LoopCraft Wavetable instrument, ported as it is.
//!
//! Every table is made here from formulas, the first time one is needed: no table data is stored or loaded. A table is
//! [`FRAMES`] single-cycle waves; each frame is described by its harmonic spectrum (`partial`: Fourier series of the
//! classic shapes and of a pulse, a moving resonance, a sweep along the harmonic series) and turned into samples by
//! additive synthesis, done with an inverse FFT (radix-2 Cooley-Tukey).
//!
//! Band-limiting is by mip-mapping, one level per octave: level `k` keeps only the first `512 >> k` harmonics of every
//! frame, and a note reads the first level whose top harmonic stays under half the sample rate at its (detuned) pitch.
//!
//! The tables, the scanning oscillator, the amplitude envelope and the state-variable low-pass are those of the
//! Wavetable instrument of LoopCraft (<https://github.com/storytold/loopcraft>, dual MIT / Apache-2.0); see
//! `THIRD_PARTY_NOTICES.md`. Parameter ranges and defaults are the original's. Only the host plumbing differs: the
//! polyphony (16 voices, oldest released stolen first), the velocity (a linear gain) and the pitch bend.

use std::f32::consts::PI;
use std::sync::OnceLock;

use crate::ProcessContext;
use crate::instrument::Instrument;

/// Waves per table.
pub const FRAMES: usize = 32;
/// Tables: Shapes, Pulse width, Formant, Harmonics.
pub const TABLES: usize = 4;
/// The number of parameters, Enable (p0) included.
pub const PARAMETERS: usize = 14;
pub const P_TABLE: usize = 1;
pub const P_POSITION: usize = 2;
pub const P_LFO_RATE: usize = 3;
pub const P_LFO_DEPTH: usize = 4;
pub const P_UNISON: usize = 5;
pub const P_DETUNE: usize = 6;
pub const P_SPREAD: usize = 7;
pub const P_CUTOFF: usize = 8;
pub const P_RESONANCE: usize = 9;
pub const P_ATTACK: usize = 10;
pub const P_DECAY: usize = 11;
pub const P_SUSTAIN: usize = 12;
pub const P_RELEASE: usize = 13;

/// Harmonics in the lowest octave's level; each level above halves them, down to a sine.
const TOP: usize = 512;
const LEVELS: usize = 10;
const MAX_LEN: usize = 2048;
pub const MAX_UNISON: usize = 7;
const MAX_VOICES: usize = 16;
/// Detune of the outermost unison voices at full detune, as a fraction of the frequency.
const DETUNE: f32 = 0.02;

// ---- the laws the parameter table shows (all the original's: linear ranges, 0..1 on the host) ----

/// The table a menu value picks.
pub fn table_index(v: f32) -> usize {
    ((v.clamp(0.0, 1.0) * (TABLES - 1) as f32).round() as usize).min(TABLES - 1)
}

/// Unison voices, 1 to 7 (the original's "voice count minus one" choice).
pub fn unison_count(v: f32) -> usize {
    1 + (v.clamp(0.0, 1.0) * (MAX_UNISON - 1) as f32).round() as usize
}

/// LFO rate, 0.05 to 20 Hz, linear.
pub fn lfo_hz(v: f32) -> f32 {
    0.05 + 19.95 * v.clamp(0.0, 1.0)
}

/// Attack time, 0 to 2 s, linear.
pub fn attack_seconds(v: f32) -> f32 {
    2.0 * v.clamp(0.0, 1.0)
}

/// Decay and release time, 0 to 4 s, linear.
pub fn long_seconds(v: f32) -> f32 {
    4.0 * v.clamp(0.0, 1.0)
}

/// Filter cutoff, 20 Hz to 20 kHz, exponential.
pub fn cutoff_hz(v: f32) -> f32 {
    20.0 * 1000f32.powf(v.clamp(0.0, 1.0))
}

fn note_hz(key: f32) -> f32 {
    440.0 * 2f32.powf((key - 69.0) / 12.0)
}

/// Balance-style pan: centre leaves both sides at unity, hard left or right silences the other side.
fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    (1.0 - p.max(0.0), 1.0 + p.min(0.0))
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn svf_g(cutoff_hz: f32, sample_rate: f32) -> f32 {
    (PI * (cutoff_hz.clamp(10.0, sample_rate * 0.49) / sample_rate)).tan()
}

/// Topology-preserving state-variable filter (low output only).
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// `k = 1/Q` (2 = no resonance, towards 0 = self-oscillation).
    fn low(&mut self, x: f32, g: f32, k: f32) -> f32 {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !self.ic1.is_finite() || !self.ic2.is_finite() {
            *self = Svf::default();
        }
        v2
    }
}

/// Envelope generator: linear attack, exponential decay and release.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Release,
    Done,
}

#[derive(Clone, Copy)]
struct Env {
    stage: Stage,
    level: f32,
    attack_inc: f32,
    decay_k: f32,
    release_k: f32,
    sustain: f32,
}

impl Env {
    fn new(attack: f32, decay: f32, sustain: f32, release: f32, sample_rate: f32) -> Self {
        let k = |secs: f32| (-5.0 / (secs.max(0.001) * sample_rate)).exp();
        Env {
            stage: Stage::Attack,
            level: 0.0,
            attack_inc: 1.0 / (attack.max(0.0005) * sample_rate),
            decay_k: k(decay),
            release_k: k(release),
            sustain: sustain.clamp(0.0, 1.0),
        }
    }

    fn release(&mut self) {
        if self.stage != Stage::Done {
            self.stage = Stage::Release;
        }
    }

    fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += self.attack_inc;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => self.level = self.sustain + (self.level - self.sustain) * self.decay_k,
            Stage::Release => {
                self.level *= self.release_k;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Done;
                }
            }
            Stage::Done => {}
        }
        self.level
    }
}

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

/// The level of `table` whose harmonics all fit under Nyquist at `inc` (frequency / sample rate).
fn level(table: usize, inc: f32) -> Option<&'static Level> {
    static BANK: OnceLock<Vec<Vec<Level>>> = OnceLock::new();
    let k = (0..LEVELS)
        .find(|k| (TOP >> k) as f32 * inc <= 0.5)
        .unwrap_or(LEVELS - 1);
    BANK.get_or_init(|| (0..TABLES).map(build).collect())
        .get(table)?
        .get(k)
}

/// Builds every table now (the app thread), so that no note ever has to.
fn warm_up() {
    let _ = level(0, 0.0);
}

/// Up to seven detuned, panned readers of one table level, with an LFO on the table position.
struct Scanner {
    level: &'static Level,
    /// The table, the fastest reader's increment and the pitch bend the level was picked for.
    table: usize,
    top: f32,
    bend: f32,
    /// Phase, increment, left gain, right gain.
    voices: [(f32, f32, f32, f32); MAX_UNISON],
    count: usize,
    position: f32,
    lfo: f32,
    lfo_inc: f32,
    lfo_depth: f32,
}

impl Scanner {
    /// `inc` is the note's frequency / sample rate.
    fn new(p: &[f32; PARAMETERS], inc: f32, sample_rate: f32) -> Option<Self> {
        let inc = inc.clamp(0.0, 0.5);
        let count = unison_count(p[P_UNISON]);
        let (detune, spread) = (p[P_DETUNE] * DETUNE, p[P_SPREAD]);
        let (table, top) = (table_index(p[P_TABLE]), inc * (1.0 + detune));
        let level = level(table, top)?;
        let amp = 0.35 / (count as f32).sqrt();
        let voices = std::array::from_fn(|i| {
            // -1..1 across the voices: the flattest is the leftmost.
            let offset = if count > 1 {
                i as f32 / (count - 1) as f32 * 2.0 - 1.0
            } else {
                0.0
            };
            let (l, r) = pan_gains(offset * spread);
            (
                (i as f32 * 0.137).fract(),
                inc * (1.0 + offset * detune),
                l * amp,
                r * amp,
            )
        });
        // The LFO is a triangle starting at its centre, going up.
        let mut scanner = Scanner {
            level,
            table,
            top,
            bend: 1.0,
            voices,
            count,
            position: 0.0,
            lfo: 0.25,
            lfo_inc: 0.0,
            lfo_depth: 0.0,
        };
        scanner.follow(p, sample_rate);
        Some(scanner)
    }

    /// Takes from `p` what can move while a note is held: where the table is read and its LFO.
    fn follow(&mut self, p: &[f32; PARAMETERS], sample_rate: f32) {
        (self.position, self.lfo_inc, self.lfo_depth) = (
            p[P_POSITION].clamp(0.0, 1.0),
            lfo_hz(p[P_LFO_RATE]) / sample_rate,
            p[P_LFO_DEPTH].clamp(0.0, 1.0),
        );
    }

    /// `bend` is the pitch ratio of a glide (1 = the note's own pitch).
    fn next(&mut self, bend: f32) -> (f32, f32) {
        // A bent note moves to the level whose harmonics fit under Nyquist at its new pitch.
        if bend != self.bend {
            self.bend = bend;
            self.level = level(self.table, self.top * bend).unwrap_or(self.level);
        }
        self.lfo = fract(self.lfo + self.lfo_inc);
        let sweep = 1.0 - 4.0 * (self.lfo - 0.5).abs();
        let scan =
            (self.position + self.lfo_depth * sweep * 0.5).clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        let frame = (scan as usize).min(FRAMES - 2);
        let blend = scan - frame as f32;
        let len = self.level.len;
        let Some((a, b)) = self
            .level
            .data
            .get(frame * len..(frame + 2) * len)
            .map(|rows| rows.split_at(len))
        else {
            return (0.0, 0.0);
        };
        let (mut l, mut r) = (0.0, 0.0);
        for (phase, inc, left, right) in self.voices.iter_mut().take(self.count) {
            let x = *phase * len as f32;
            let whole = x as usize;
            let i = whole & (len - 1);
            let (j, t) = ((i + 1) & (len - 1), fract(x - whole as f32));
            let read = |row: &[f32]| {
                let (p, q) = (
                    row.get(i).copied().unwrap_or(0.0),
                    row.get(j).copied().unwrap_or(0.0),
                );
                p + (q - p) * t
            };
            let (lower, upper) = (read(a), read(b));
            let s = lower + (upper - lower) * blend;
            l += s * *left;
            r += s * *right;
            *phase = fract(*phase + *inc * bend);
        }
        (l, r)
    }
}

// ---- the instrument ----

struct Voice {
    key: u8,
    held: bool,
    age: u64,
    gain: f32,
    note_pan: (f32, f32),
    scanner: Scanner,
    env: Env,
    /// The low-pass of each side, with its coefficients, while the cutoff is not all the way open.
    filter: Option<([Svf; 2], f32, f32)>,
}

pub struct Wavetable {
    sample_rate: f32,
    params: [f32; PARAMETERS],
    voices: [Option<Voice>; MAX_VOICES],
    clock: u64,
    bend: f32,
}

impl Wavetable {
    /// Builds the instrument. The wavetables are made here, on the calling (app) thread, the first time.
    pub fn new(sample_rate: f32) -> Self {
        warm_up();
        Self {
            sample_rate: sample_rate.max(8000.0),
            params: Self::defaults(),
            voices: std::array::from_fn(|_| None),
            clock: 0,
            bend: 1.0,
        }
    }

    /// The original's defaults on the host's 0..1 scale.
    pub fn defaults() -> [f32; PARAMETERS] {
        let mut p = [0.0; PARAMETERS];
        p[0] = 1.0;
        p[P_POSITION] = 0.5;
        p[P_LFO_RATE] = (1.0 - 0.05) / 19.95;
        p[P_DETUNE] = 0.25;
        p[P_SPREAD] = 0.5;
        p[P_CUTOFF] = 1.0;
        p[P_ATTACK] = 0.005 / 2.0;
        p[P_DECAY] = 0.3 / 4.0;
        p[P_SUSTAIN] = 0.7;
        p[P_RELEASE] = 0.2 / 4.0;
        p
    }

    /// The low-pass the cutoff and resonance describe, or none while the cutoff is all the way open.
    fn low_pass(&self, previous: Option<([Svf; 2], f32, f32)>) -> Option<([Svf; 2], f32, f32)> {
        let cut = self.params[P_CUTOFF].clamp(0.0, 1.0);
        if cut >= 0.995 {
            return None;
        }
        let res = self.params[P_RESONANCE].clamp(0.0, 1.0);
        let state = previous.map_or([Svf::default(); 2], |f| f.0);
        Some((
            state,
            svf_g(cutoff_hz(cut), self.sample_rate),
            2.0 - 1.9 * res,
        ))
    }

    fn pick_voice(&self, key: u8) -> usize {
        let same = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.key == key));
        if let Some(i) = same.or_else(|| self.voices.iter().position(Option::is_none)) {
            return i;
        }
        // Steal the oldest released voice, else the oldest.
        let oldest = |only_released: bool| {
            (self.voices.iter().enumerate())
                .filter_map(|(i, v)| v.as_ref().map(|v| (i, v)))
                .filter(|(_, v)| !only_released || !v.held)
                .min_by_key(|(_, v)| v.age)
                .map(|(i, _)| i)
        };
        oldest(true).or_else(|| oldest(false)).unwrap_or(0)
    }
}

impl Instrument for Wavetable {
    fn set_parameter(&mut self, index: usize, value: f32) {
        if index < PARAMETERS {
            self.params[index] = if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }

    fn note_on(&mut self, key: u8, velocity: f32, pan: f32) {
        let p = self.params;
        let Some(scanner) = Scanner::new(
            &p,
            note_hz(f32::from(key)) / self.sample_rate,
            self.sample_rate,
        ) else {
            return;
        };
        let i = self.pick_voice(key);
        self.clock += 1;
        let env = Env::new(
            attack_seconds(p[P_ATTACK]),
            long_seconds(p[P_DECAY]),
            p[P_SUSTAIN],
            long_seconds(p[P_RELEASE]),
            self.sample_rate,
        );
        let filter = self.low_pass(None);
        self.voices[i] = Some(Voice {
            key,
            held: true,
            age: self.clock,
            gain: if velocity.is_finite() {
                velocity.clamp(0.0, 1.5)
            } else {
                0.0
            },
            note_pan: pan_gains(((pan * 255.0 - 127.0) / 127.0).clamp(-1.0, 1.0)),
            scanner,
            env,
            filter,
        });
    }

    fn note_off(&mut self, key: u8) {
        for v in self
            .voices
            .iter_mut()
            .flatten()
            .filter(|v| v.held && v.key == key)
        {
            v.held = false;
            v.env.release();
        }
    }

    fn all_notes_off(&mut self) {
        for v in self.voices.iter_mut().flatten().filter(|v| v.held) {
            v.held = false;
            v.env.release();
        }
    }

    fn reset(&mut self) {
        self.voices = std::array::from_fn(|_| None);
        self.bend = 1.0;
    }

    fn set_controller(&mut self, index: usize, value: f32) {
        if index == 4 {
            self.bend = 2f32.powf((4.0 * value.clamp(0.0, 1.0) - 2.0) / 12.0);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], context: ProcessContext) {
        let _ = context;
        let p = self.params;
        let sr = self.sample_rate;
        let bend = self.bend;
        let frames = left.len().min(right.len());
        for i in 0..MAX_VOICES {
            // The held notes follow the knobs: the table position, the LFO and the filter.
            let refilter = self.voices[i].as_ref().map(|v| v.filter);
            let filter = refilter.map(|f| self.low_pass(f));
            let Some(v) = self.voices[i].as_mut() else {
                continue;
            };
            v.scanner.follow(&p, sr);
            if let Some(filter) = filter {
                v.filter = filter;
            }
            let mut ended = false;
            for n in 0..frames {
                let level = v.env.next();
                if v.env.stage == Stage::Done {
                    ended = true;
                    break;
                }
                let (mut l, mut r) = v.scanner.next(bend);
                if let Some(([fl, fr], g, k)) = &mut v.filter {
                    (l, r) = (fl.low(l, *g, *k), fr.low(r, *g, *k));
                }
                let gain = level * v.gain;
                left[n] += l * gain * v.note_pan.0;
                right[n] += r * gain * v.note_pan.1;
            }
            if ended {
                self.voices[i] = None;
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
            let (mut a, mut b) = (vec![0.0; 256], vec![0.0; 256]);
            w.process(&mut a, &mut b, context());
            l.extend(a);
            r.extend(b);
        }
        (l, r)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn silent_without_notes() {
        let mut w = Wavetable::new(48_000.0);
        let (l, r) = render(&mut w, 4);
        assert!(l.iter().chain(&r).all(|x| *x == 0.0));
    }

    #[test]
    fn every_table_sounds_and_stays_finite() {
        for t in 0..TABLES {
            let mut w = Wavetable::new(48_000.0);
            w.set_parameter(P_TABLE, t as f32 / (TABLES - 1) as f32);
            for key in [24u8, 60, 96, 120] {
                w.note_on(key, 1.0, 0.5);
            }
            let (l, r) = render(&mut w, 40);
            assert!(
                l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 4.0),
                "table {t}"
            );
            assert!(rms(&l) > 1e-3, "table {t} is silent");
        }
    }

    #[test]
    fn position_changes_the_sound() {
        let tail = |pos: f32| {
            let mut w = Wavetable::new(48_000.0);
            w.set_parameter(P_POSITION, pos);
            w.note_on(48, 1.0, 0.5);
            render(&mut w, 40).0
        };
        let (a, b) = (tail(0.0), tail(0.9));
        assert!(a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f32>() > 1.0);
    }

    #[test]
    fn closing_the_cutoff_darkens_the_note() {
        let energy = |cut: f32| {
            let mut w = Wavetable::new(48_000.0);
            w.set_parameter(P_TABLE, 2.0 / 3.0);
            w.set_parameter(P_CUTOFF, cut);
            w.note_on(48, 1.0, 0.5);
            let (l, _) = render(&mut w, 40);
            // The sum of squared differences is the high-frequency content.
            l.windows(2).map(|p| (p[1] - p[0]).powi(2)).sum::<f32>()
        };
        assert!(energy(0.3) < energy(1.0) * 0.5);
    }

    #[test]
    fn release_ends_the_voice() {
        let mut w = Wavetable::new(48_000.0);
        w.note_on(60, 1.0, 0.5);
        render(&mut w, 8);
        w.note_off(60);
        let (l, _) = render(&mut w, 400);
        assert!(l[l.len() - 256..].iter().all(|x| *x == 0.0));
        assert!(w.voices.iter().all(Option::is_none));
    }

    #[test]
    fn reset_silences_at_once() {
        let mut w = Wavetable::new(48_000.0);
        w.note_on(60, 1.0, 0.5);
        render(&mut w, 4);
        w.reset();
        let (l, r) = render(&mut w, 2);
        assert!(l.iter().chain(&r).all(|x| *x == 0.0));
    }

    #[test]
    fn many_notes_steal_voices_without_panicking() {
        let mut w = Wavetable::new(48_000.0);
        for key in 20..90u8 {
            w.note_on(key, 0.8, 0.5);
        }
        let (l, r) = render(&mut w, 8);
        assert!(l.iter().chain(&r).all(|x| x.is_finite()));
        assert!(w.voices.iter().flatten().count() <= MAX_VOICES);
    }

    #[test]
    fn the_originals_defaults_and_laws() {
        let d = Wavetable::defaults();
        assert!((lfo_hz(d[P_LFO_RATE]) - 1.0).abs() < 1e-4);
        assert!((attack_seconds(d[P_ATTACK]) - 0.005).abs() < 1e-6);
        assert!((long_seconds(d[P_DECAY]) - 0.3).abs() < 1e-6);
        assert!((long_seconds(d[P_RELEASE]) - 0.2).abs() < 1e-6);
        assert_eq!((table_index(0.0), table_index(1.0)), (0, TABLES - 1));
        assert_eq!((unison_count(0.0), unison_count(1.0)), (1, MAX_UNISON));
        assert!((cutoff_hz(0.0) - 20.0).abs() < 1e-3 && (cutoff_hz(1.0) - 20_000.0).abs() < 1.0);
    }
}
