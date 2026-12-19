// SPDX-License-Identifier: GPL-3.0-or-later
// Honeydew's own additions in the ML Studio style: a bitcrusher, a harmonic exciter, a spectral compressor, and four modulation effects after Loopcraft's.
use crate::*;
use ml_small_fx::{Card, Control, Mark, Setting};

pub type Bitcrusher = Fx<Crusher>;
pub type Exciter = Fx<Excite>;
pub type SpectralCompressor = Fx<Spectral>;

const fn setting(id: &'static str, name: &'static str, range: (i32, i32), start: i32) -> Setting {
    Setting {
        id,
        name,
        range,
        start,
        magnet: None,
    }
}
const fn output() -> Setting {
    Setting {
        id: "output",
        name: "Output",
        range: (-240, 120),
        start: 0,
        magnet: Some(0),
    }
}
const fn card(n: usize, heading: &'static str) -> Card {
    Card {
        x0: 8. + 124. * n as f32,
        x1: 124. + 124. * n as f32,
        y0: 28.,
        y1: 153.,
        heading,
    }
}
const fn knob(n: usize, id: &'static str, bipolar: bool) -> Control {
    Control::Knob {
        id,
        cx: 66. + 124. * n as f32,
        cy: 85.,
        r: 24.,
        caption: "",
        bipolar,
    }
}
const fn mark(n: usize) -> Mark {
    Mark {
        x: 124. * n as f32,
        y: 172.,
        anchor: 1.,
        stacked: false,
    }
}
fn db(v: i32) -> f64 {
    10f64.powf(v as f64 / 200.)
}
/// A typed value: its leading number times `scale`, kept in the setting's range.
fn parse_with(spec: &Spec, scales: &[f64], k: usize, s: &str) -> Option<i32> {
    let v = s
        .split_whitespace()
        .next()?
        .split(':')
        .next()?
        .trim_end_matches('%')
        .parse::<f64>()
        .ok()?;
    if !v.is_finite() {
        return None;
    }
    let p = spec.settings.get(k)?;
    Some(((v * scales.get(k)?).round() as i32).clamp(p.range.0, p.range.1))
}
fn tenths(v: i32) -> String {
    format!("{:+.1} dB", v as f64 / 10.)
}
fn percent(v: i32) -> String {
    format!("{:.0}%", v as f64 / 10.)
}
/// A panel with a few lines of text under the cards.
pub struct Notes(pub &'static [&'static str]);
impl Extension for Notes {
    fn paint(&self, c: &mut Canvas, _: &dyn ml_small_fx::view::Model) {
        if !os_plugkit::visibility::stock_dsp_controls() {
            return;
        }
        for (i, line) in self.0.iter().enumerate() {
            text(c, 16., 163. + 16. * i as f32, line);
        }
    }
    fn click(&self, _: f32, _: f32, _: Option<&Arc<dyn GuiContext>>) -> bool {
        false
    }
}

// ---- Bitcrusher ----

pub static CRUSHER: Spec = Spec {
    name: "Rind Bitcrusher",
    word: "BITCRUSHER",
    about: "Honeydew's bitcrusher in the ML Studio look.",
    settings: &[
        setting("bits", "Bits", (1, 16), 8),
        setting("rate", "Downsample", (1, 64), 1),
        setting("mix", "Mix", (0, 1000), 1000),
        output(),
    ],
    studio_settings: 4,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: (512, 190),
    cards: &[
        card(0, "BITS"),
        card(1, "DOWNSAMPLE"),
        card(2, "MIX"),
        card(3, "OUTPUT"),
    ],
    controls: &[
        knob(0, "bits", false),
        knob(1, "rate", false),
        knob(2, "mix", false),
        knob(3, "output", true),
    ],
    display: None,
    mark: mark(4),
    hint: None,
    labels: &[],
    text: crusher_text,
    parse: crusher_parse,
    sound: |_, _| unreachable!(),
    rings: false,
};
fn crusher_text(k: usize, v: i32) -> String {
    match k {
        0 => format!("{v} bit"),
        1 => format!("1/{v}"),
        2 => percent(v),
        3 => tenths(v),
        _ => String::new(),
    }
}
fn crusher_parse(k: usize, s: &str) -> Option<i32> {
    parse_with(&CRUSHER, &[1., 1., 10., 10.], k, s)
}
#[derive(Default)]
pub struct Crusher {
    held: [f32; 2],
    count: [u32; 2],
}
impl Unit for Crusher {
    const SPEC: &'static Spec = &CRUSHER;
    const ID: &'static str = "org.honeydew.ml-bitcrusher";
    const CLASS: [u8; 16] = *b"MLBitcrusher0001";
    fn prepare(&mut self, _: f32, p: &FxParams) {
        self.reset(p)
    }
    fn reset(&mut self, _: &FxParams) {
        *self = Self::default();
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let half = (1u32 << (p.v(0).clamp(1, 16) - 1)) as f32;
        let every = p.v(1).clamp(1, 64) as u32;
        let mix = p.v(2) as f32 / 1000.;
        let gain = db(p.v(3)) as f32;
        for (ch, buf) in [l, r].into_iter().enumerate() {
            for s in buf.iter_mut() {
                let dry = if s.is_finite() { *s } else { 0. };
                if self.count[ch] == 0 {
                    self.held[ch] = (dry.clamp(-1., 1.) * half).round() / half;
                }
                self.count[ch] = (self.count[ch] + 1) % every;
                *s = (dry + (self.held[ch] - dry) * mix) * gain;
            }
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Fewer bits coarsen each sample; Downsample holds every Nth sample.",
        ]))
    }
}

// ---- Exciter ----

pub static EXCITER: Spec = Spec {
    name: "Rind Exciter",
    word: "EXCITER",
    about: "Honeydew's harmonic exciter in the ML Studio look.",
    settings: &[
        setting("freq", "Frequency", (500, 16000), 3000),
        setting("drive", "Drive", (0, 360), 120),
        setting("amount", "Amount", (0, 1000), 300),
        output(),
    ],
    studio_settings: 4,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: (512, 190),
    cards: &[
        card(0, "FREQUENCY"),
        card(1, "DRIVE"),
        card(2, "AMOUNT"),
        card(3, "OUTPUT"),
    ],
    controls: &[
        knob(0, "freq", false),
        knob(1, "drive", false),
        knob(2, "amount", false),
        knob(3, "output", true),
    ],
    display: None,
    mark: mark(4),
    hint: None,
    labels: &[],
    text: exciter_text,
    parse: exciter_parse,
    sound: |_, _| unreachable!(),
    rings: false,
};
fn exciter_text(k: usize, v: i32) -> String {
    match k {
        0 => format!("{v} Hz"),
        1 => format!("{:.1} dB", v as f64 / 10.),
        2 => percent(v),
        3 => tenths(v),
        _ => String::new(),
    }
}
fn exciter_parse(k: usize, s: &str) -> Option<i32> {
    parse_with(&EXCITER, &[1., 10., 10., 10.], k, s)
}
#[derive(Default, Clone, Copy)]
struct Pole(f32);
impl Pole {
    /// The high-passed sample: the input minus a one-pole low-pass of coefficient `a`.
    fn high(&mut self, x: f32, a: f32) -> f32 {
        self.0 += a * (x - self.0);
        x - self.0
    }
}
#[derive(Default)]
pub struct Excite {
    rate: f32,
    before: [[Pole; 2]; 2],
    after: [[Pole; 2]; 2],
}
impl Unit for Excite {
    const SPEC: &'static Spec = &EXCITER;
    const ID: &'static str = "org.honeydew.ml-exciter";
    const CLASS: [u8; 16] = *b"MLExciter0000001";
    fn prepare(&mut self, rate: f32, p: &FxParams) {
        self.reset(p);
        self.rate = rate;
    }
    fn reset(&mut self, _: &FxParams) {
        let rate = self.rate;
        *self = Self::default();
        self.rate = rate;
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let rate = self.rate.max(8000.);
        let freq = (p.v(0) as f32).min(rate * 0.45);
        let a = 1. - (-std::f32::consts::TAU * freq / rate).exp();
        let drive = db(p.v(1)) as f32;
        let amount = p.v(2) as f32 / 1000.;
        let gain = db(p.v(3)) as f32;
        let bias = 0.2f32;
        let rest = bias.tanh();
        for (ch, buf) in [l, r].into_iter().enumerate() {
            for s in buf.iter_mut() {
                let dry = if s.is_finite() { *s } else { 0. };
                let first = self.before[ch][0].high(dry, a);
                let high = self.before[ch][1].high(first, a);
                let sat = (high * drive + bias).tanh() - rest;
                let first = self.after[ch][0].high(sat, a);
                let sat = self.after[ch][1].high(first, a);
                *s = (dry + sat * amount) * gain;
            }
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Saturates only what is above Frequency and adds it back to the dry signal.",
        ]))
    }
}

// ---- Spectral compressor ----

pub static SPECTRAL: Spec = Spec {
    name: "Rind Spectral Compressor",
    word: "SPECTRAL COMPRESSOR",
    about: "Honeydew's spectral compressor in the ML Studio look.",
    settings: &[
        setting("threshold", "Threshold", (-600, 0), -300),
        setting("ratio", "Ratio", (10, 200), 40),
        setting("attack", "Attack", (1, 500), 30),
        setting("release", "Release", (10, 2000), 300),
        setting("mix", "Mix", (0, 1000), 1000),
        output(),
    ],
    studio_settings: 6,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: (760, 190),
    cards: &[
        card(0, "THRESHOLD"),
        card(1, "RATIO"),
        card(2, "ATTACK"),
        card(3, "RELEASE"),
        card(4, "MIX"),
        card(5, "OUTPUT"),
    ],
    controls: &[
        knob(0, "threshold", false),
        knob(1, "ratio", false),
        knob(2, "attack", false),
        knob(3, "release", false),
        knob(4, "mix", false),
        knob(5, "output", true),
    ],
    display: None,
    mark: mark(6),
    hint: None,
    labels: &[],
    text: spectral_text,
    parse: spectral_parse,
    sound: |_, _| unreachable!(),
    rings: true,
};
fn spectral_text(k: usize, v: i32) -> String {
    match k {
        0 => format!("{:.1} dB", v as f64 / 10.),
        1 => format!("{:.1}:1", v as f64 / 10.),
        2 | 3 => format!("{v} ms"),
        4 => percent(v),
        5 => tenths(v),
        _ => String::new(),
    }
}
fn spectral_parse(k: usize, s: &str) -> Option<i32> {
    parse_with(&SPECTRAL, &[10., 10., 1., 1., 10., 10.], k, s)
}

const N: usize = 2048;
const HOP: usize = 512;
const BINS: usize = N / 2 + 1;
/// A full-scale sine's bin magnitude under the square-root Hann window: the level the threshold is measured from.
const REF: f32 = N as f32 * 0.3183;

struct Fft {
    cos: Vec<f32>,
    sin: Vec<f32>,
    rev: Vec<u16>,
}
impl Fft {
    fn new() -> Self {
        let bits = N.trailing_zeros();
        Self {
            cos: (0..N / 2)
                .map(|k| (-std::f64::consts::TAU * k as f64 / N as f64).cos() as f32)
                .collect(),
            sin: (0..N / 2)
                .map(|k| (-std::f64::consts::TAU * k as f64 / N as f64).sin() as f32)
                .collect(),
            rev: (0..N)
                .map(|i| (i.reverse_bits() >> (usize::BITS - bits)) as u16)
                .collect(),
        }
    }
    /// An in-place transform (unscaled; the inverse is conjugated).
    fn run(&self, re: &mut [f32], im: &mut [f32], inverse: bool) {
        for i in 0..N {
            let j = self.rev[i] as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= N {
            let half = len / 2;
            let step = N / len;
            for start in (0..N).step_by(len) {
                for k in 0..half {
                    let c = self.cos[k * step];
                    let s = if inverse {
                        -self.sin[k * step]
                    } else {
                        self.sin[k * step]
                    };
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
    }
}
struct Channel {
    input: Vec<f32>,
    acc: Vec<f32>,
    env: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
}
impl Channel {
    fn new() -> Self {
        Self {
            input: vec![0.; N],
            acc: vec![0.; N],
            env: vec![-120.; BINS],
            re: vec![0.; N],
            im: vec![0.; N],
        }
    }
}
pub struct Spectral {
    rate: f32,
    fft: Fft,
    window: Vec<f32>,
    ch: [Channel; 2],
    pos: usize,
}
impl Default for Spectral {
    fn default() -> Self {
        Self {
            rate: 48000.,
            fft: Fft::new(),
            window: (0..N)
                .map(|n| {
                    let hann = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / N as f64).cos();
                    hann.sqrt() as f32
                })
                .collect(),
            ch: [Channel::new(), Channel::new()],
            pos: 0,
        }
    }
}
impl Spectral {
    /// One frame of channel `c`, ending at `pos`: the oldest `N` samples, compressed bin by bin.
    fn frame(&mut self, c: usize, threshold: f32, slope: f32, attack: f32, release: f32) {
        let ch = &mut self.ch[c];
        for n in 0..N {
            ch.re[n] = ch.input[(self.pos + n) % N] * self.window[n];
            ch.im[n] = 0.;
        }
        self.fft.run(&mut ch.re, &mut ch.im, false);
        for k in 0..BINS {
            let mag = ch.re[k].hypot(ch.im[k]) / REF;
            let level = 20. * mag.max(1e-9).log10();
            let env = &mut ch.env[k];
            let coef = if level > *env { attack } else { release };
            *env = level + coef * (*env - level);
            let over = *env - threshold;
            let gain = if over > 0. {
                10f32.powf(-over * slope / 20.)
            } else {
                1.
            };
            ch.re[k] *= gain;
            ch.im[k] *= gain;
            if k > 0 && k < N / 2 {
                ch.re[N - k] = ch.re[k];
                ch.im[N - k] = -ch.im[k];
            }
        }
        self.fft.run(&mut ch.re, &mut ch.im, true);
        let scale = 0.5 / N as f32;
        for n in 0..N {
            ch.acc[(self.pos + n) % N] += ch.re[n] * self.window[n] * scale;
        }
    }
}
impl Unit for Spectral {
    const SPEC: &'static Spec = &SPECTRAL;
    const ID: &'static str = "org.honeydew.ml-spectral-compressor";
    const CLASS: [u8; 16] = *b"MLSpectralComp01";
    const LATENCY: u32 = N as u32;
    fn prepare(&mut self, rate: f32, p: &FxParams) {
        self.reset(p);
        self.rate = rate;
    }
    fn reset(&mut self, _: &FxParams) {
        self.ch = [Channel::new(), Channel::new()];
        self.pos = 0;
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let threshold = p.v(0) as f32 / 10.;
        let slope = 1. - 10. / p.v(1).max(10) as f32;
        let frame_s = HOP as f32 / self.rate.max(8000.);
        let coef = |ms: i32| (-frame_s / (ms.max(1) as f32 / 1000.)).exp();
        let (attack, release) = (coef(p.v(2)), coef(p.v(3)));
        let mix = p.v(4) as f32 / 1000.;
        let gain = db(p.v(5)) as f32;
        for i in 0..l.len() {
            for (c, buf) in [&mut *l, &mut *r].into_iter().enumerate() {
                let x = if buf[i].is_finite() { buf[i] } else { 0. };
                let ch = &mut self.ch[c];
                let dry = ch.input[self.pos];
                ch.input[self.pos] = x;
                let wet = ch.acc[self.pos];
                ch.acc[self.pos] = 0.;
                buf[i] = (dry + (wet - dry) * mix) * gain;
            }
            self.pos = (self.pos + 1) % N;
            if self.pos % HOP == 0 {
                for c in 0..2 {
                    self.frame(c, threshold, slope, attack, release);
                }
            }
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Compresses every frequency on its own, so loud peaks are tamed where they are.",
            "Reports 2048 samples of latency, which the host compensates.",
        ]))
    }
}

// ---- Loopcraft's modulation effects ----
//
// Ring Modulator, Auto-Pan, Lo-Fi and Vowel Filter are Loopcraft's (storytold/loopcraft, MIT OR Apache-2.0,
// `crates/audio/src/fx.rs`, `lofi.rs` and `vocoder.rs`), written again here in the `Unit` shape. The algorithms
// are the same; the code is not copied, and the controls are fewer (see each panel's note).

pub type RingModulator = Fx<Ring>;
pub type AutoPan = Fx<Pan>;
pub type LoFi = Fx<Worn>;
pub type VowelFilter = Fx<Vowel>;

const fn wide(n: usize) -> (u32, u32) {
    (16 + 124 * n as u32, 190)
}
fn hz100(v: i32) -> String {
    format!("{:.2} Hz", v as f64 / 100.)
}
fn unit_rand(state: &mut u32) -> f32 {
    // xorshift32: the same sequence on every run, so two renders of a song match.
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2. - 1.
}
fn clean(x: f32) -> f32 {
    if x.is_finite() { x } else { 0. }
}
fn cycle(phase: f32) -> f32 {
    phase - phase.floor()
}

/// A band-pass biquad at unity gain in the middle of its band (transposed direct form II).
#[derive(Default, Clone, Copy)]
struct Band {
    b0: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
impl Band {
    fn tune(&mut self, hz: f32, q: f32, rate: f32) {
        let w = std::f32::consts::TAU * hz.clamp(20., rate * 0.45) / rate;
        let alpha = w.sin() / (2. * q);
        let a0 = 1. + alpha;
        self.b0 = alpha / a0;
        self.a1 = -2. * w.cos() / a0;
        self.a2 = (1. - alpha) / a0;
    }
    fn step(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.z2 - self.a1 * y;
        self.z2 = -self.b0 * x - self.a2 * y;
        if y.is_finite() { y } else { 0. }
    }
}

// ---- Ring Modulator ----

pub static RING: Spec = Spec {
    name: "Rind Ring Modulator",
    word: "RING MODULATOR",
    about: "Ring modulation after Loopcraft's, in the ML Studio look.",
    settings: &[
        setting("freq", "Frequency", (20, 8000), 300),
        setting("wobble", "Wobble", (0, 1000), 0),
        setting("mix", "Mix", (0, 1000), 1000),
        output(),
    ],
    studio_settings: 4,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: (512, 190),
    cards: &[
        card(0, "FREQUENCY"),
        card(1, "WOBBLE"),
        card(2, "MIX"),
        card(3, "OUTPUT"),
    ],
    controls: &[
        knob(0, "freq", false),
        knob(1, "wobble", false),
        knob(2, "mix", false),
        knob(3, "output", true),
    ],
    display: None,
    mark: mark(4),
    hint: None,
    labels: &[],
    text: ring_text,
    parse: ring_parse,
    sound: |_, _| unreachable!(),
    rings: false,
};
fn ring_text(k: usize, v: i32) -> String {
    match k {
        0 => format!("{v} Hz"),
        1 | 2 => percent(v),
        3 => tenths(v),
        _ => String::new(),
    }
}
fn ring_parse(k: usize, s: &str) -> Option<i32> {
    parse_with(&RING, &[1., 10., 10., 10.], k, s)
}
#[derive(Default)]
pub struct Ring {
    rate: f32,
    phase: f32,
    wobble: f32,
}
impl Unit for Ring {
    const SPEC: &'static Spec = &RING;
    const ID: &'static str = "org.honeydew.ml-ring-modulator";
    const CLASS: [u8; 16] = *b"MLRingMod0000000";
    fn prepare(&mut self, rate: f32, p: &FxParams) {
        self.reset(p);
        self.rate = rate;
    }
    fn reset(&mut self, _: &FxParams) {
        let rate = self.rate;
        *self = Self::default();
        self.rate = rate;
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let rate = self.rate.max(8000.);
        let freq = p.v(0) as f32;
        // Wobble swings the carrier up to an octave either way, four times a second.
        let swing = p.v(1) as f32 / 1000.;
        let mix = p.v(2) as f32 / 1000.;
        let gain = db(p.v(3)) as f32;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.wobble = cycle(self.wobble + 4. / rate);
            let hz = (freq * 2f32.powf(swing * (self.wobble * std::f32::consts::TAU).sin())).min(rate * 0.45);
            self.phase = cycle(self.phase + hz / rate);
            let carrier = (self.phase * std::f32::consts::TAU).sin();
            let (x, y) = (clean(*a), clean(*b));
            *a = (x + (x * carrier - x) * mix) * gain;
            *b = (y + (y * carrier - y) * mix) * gain;
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Multiplies the sound by a sine at Frequency. Wobble sweeps that sine up to an octave either way.",
        ]))
    }
}

// ---- Auto-Pan ----

pub static PAN: Spec = Spec {
    name: "Rind Auto-Pan",
    word: "AUTO-PAN",
    about: "Auto-pan after Loopcraft's, in the ML Studio look.",
    settings: &[
        setting("rate", "Rate", (1, 2000), 100),
        setting("depth", "Depth", (0, 1000), 700),
        setting("shape", "Shape", (0, 2), 0),
        setting("phase", "Offset", (0, 360), 180),
        setting("mix", "Mix", (0, 1000), 1000),
        output(),
    ],
    studio_settings: 6,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: wide(6),
    cards: &[
        card(0, "RATE"),
        card(1, "DEPTH"),
        card(2, "SHAPE"),
        card(3, "OFFSET"),
        card(4, "MIX"),
        card(5, "OUTPUT"),
    ],
    controls: &[
        knob(0, "rate", false),
        knob(1, "depth", false),
        knob(2, "shape", false),
        knob(3, "phase", false),
        knob(4, "mix", false),
        knob(5, "output", true),
    ],
    display: None,
    mark: mark(6),
    hint: None,
    labels: &[],
    text: pan_text,
    parse: pan_parse,
    sound: |_, _| unreachable!(),
    rings: false,
};
fn pan_text(k: usize, v: i32) -> String {
    match k {
        0 => hz100(v),
        1 | 4 => percent(v),
        2 => ["Sine", "Triangle", "Square"][v.clamp(0, 2) as usize].to_string(),
        3 => format!("{v}\u{b0}"),
        5 => tenths(v),
        _ => String::new(),
    }
}
fn pan_parse(k: usize, s: &str) -> Option<i32> {
    parse_with(&PAN, &[100., 10., 1., 1., 10., 10.], k, s)
}
#[derive(Default)]
pub struct Pan {
    rate: f32,
    phase: f32,
    /// The square shape's gain per side, smoothed a little so its edges do not click.
    soft: [f32; 2],
}
fn pan_wave(shape: i32, phase: f32) -> f32 {
    let t = cycle(phase);
    match shape {
        1 => 1. - (2. * t - 1.).abs(),
        2 => f32::from(t < 0.5),
        _ => 0.5 * (1. + (t * std::f32::consts::TAU).sin()),
    }
}
impl Unit for Pan {
    const SPEC: &'static Spec = &PAN;
    const ID: &'static str = "org.honeydew.ml-auto-pan";
    const CLASS: [u8; 16] = *b"MLAutoPan0000000";
    fn prepare(&mut self, rate: f32, p: &FxParams) {
        self.reset(p);
        self.rate = rate;
    }
    fn reset(&mut self, _: &FxParams) {
        let rate = self.rate;
        *self = Self::default();
        self.rate = rate;
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let rate = self.rate.max(8000.);
        let hz = p.v(0) as f32 / 100.;
        let depth = p.v(1) as f32 / 1000.;
        let shape = p.v(2).clamp(0, 2);
        let offset = p.v(3) as f32 / 360.;
        let mix = p.v(4) as f32 / 1000.;
        let gain = db(p.v(5)) as f32;
        let edge = 1. - (-1. / (0.003 * rate)).exp();
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.phase = cycle(self.phase + hz / rate);
            let mut dip = [pan_wave(shape, self.phase), pan_wave(shape, self.phase + offset)];
            if shape == 2 {
                for (soft, dip) in self.soft.iter_mut().zip(dip.iter_mut()) {
                    *soft += (*dip - *soft) * edge;
                    *dip = *soft;
                }
            }
            let (x, y) = (clean(*a), clean(*b));
            let (wet_l, wet_r) = (x * (1. - depth * dip[0]), y * (1. - depth * dip[1]));
            *a = (x + (wet_l - x) * mix) * gain;
            *b = (y + (wet_r - y) * mix) * gain;
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Dips each side's level with an LFO. Offset is how far the right trails the left: 180\u{b0} pans, 0\u{b0} is a tremolo.",
        ]))
    }
}

// ---- Lo-Fi ----

pub static WORN: Spec = Spec {
    name: "Rind Lo-Fi",
    word: "LO-FI",
    about: "Worn tape and record after Loopcraft's Lo-Fi, in the ML Studio look.",
    settings: &[
        setting("wear", "Wow & Flutter", (0, 1000), 300),
        setting("drive", "Saturation", (0, 1000), 300),
        setting("band", "Bandwidth", (1000, 20000), 8000),
        setting("noise", "Hiss & Crackle", (0, 1000), 150),
        setting("mix", "Mix", (0, 1000), 1000),
        output(),
    ],
    studio_settings: 6,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: wide(6),
    cards: &[
        card(0, "WOW & FLUTTER"),
        card(1, "SATURATION"),
        card(2, "BANDWIDTH"),
        card(3, "HISS & CRACKLE"),
        card(4, "MIX"),
        card(5, "OUTPUT"),
    ],
    controls: &[
        knob(0, "wear", false),
        knob(1, "drive", false),
        knob(2, "band", false),
        knob(3, "noise", false),
        knob(4, "mix", false),
        knob(5, "output", true),
    ],
    display: None,
    mark: mark(6),
    hint: None,
    labels: &[],
    text: worn_text,
    parse: worn_parse,
    sound: |_, _| unreachable!(),
    rings: false,
};
fn worn_text(k: usize, v: i32) -> String {
    match k {
        0 | 1 | 3 | 4 => percent(v),
        2 => format!("{v} Hz"),
        5 => tenths(v),
        _ => String::new(),
    }
}
fn worn_parse(k: usize, s: &str) -> Option<i32> {
    parse_with(&WORN, &[10., 10., 1., 10., 10., 10.], k, s)
}
/// How far the pitch wanders slowly (wow) and quivers fast (flutter), as (Hz, seconds of delay swing).
const WOW: (f32, f32) = (0.55, 0.003);
const FLUTTER: (f32, f32) = (6.8, 0.0001);
const HISS: f32 = 0.02;
const TICK: f32 = 0.5;
const TICKS: f32 = 30.;
const TICK_HZ: f32 = 3000.;
#[derive(Default)]
pub struct Worn {
    rate: f32,
    lines: [Vec<f32>; 2],
    at: usize,
    wow: f32,
    flutter: f32,
    low: [[f32; 2]; 2],
    hiss: u32,
    crackle: u32,
    ring: Band,
}
impl Unit for Worn {
    const SPEC: &'static Spec = &WORN;
    const ID: &'static str = "org.honeydew.ml-lo-fi";
    const CLASS: [u8; 16] = *b"MLLoFi0000000000";
    fn prepare(&mut self, rate: f32, p: &FxParams) {
        self.rate = rate;
        self.reset(p);
    }
    fn reset(&mut self, _: &FxParams) {
        let rate = self.rate.max(8000.);
        let size = (2. * (WOW.1 + FLUTTER.1) * rate) as usize + 8;
        *self = Self {
            rate: self.rate,
            lines: [vec![0.; size], vec![0.; size]],
            hiss: 0x1F2E_3D4C,
            crackle: 0x5A69_7887,
            ..Self::default()
        };
        self.ring.tune(TICK_HZ, 2., rate);
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let rate = self.rate.max(8000.);
        let wear = p.v(0) as f32 / 1000.;
        let drive = 1. + p.v(1) as f32 / 1000. * 5.;
        let level = 1. / drive.tanh();
        let band = p.v(2) as f32;
        let noise = p.v(3) as f32 / 1000.;
        let mix = p.v(4) as f32 / 1000.;
        let gain = db(p.v(5)) as f32;
        let (wow, flutter) = (wear * WOW.1 * rate, wear * FLUTTER.1 * rate);
        let (hiss, crackle) = (noise * HISS, noise);
        let chance = crackle * TICKS / rate;
        let pole = 1. - (-std::f32::consts::TAU * band.min(rate * 0.45) / rate).exp();
        let open = band >= 19999.;
        let size = self.lines[0].len();
        if size < 8 {
            return;
        }
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.wow = cycle(self.wow + WOW.0 / rate);
            self.flutter = cycle(self.flutter + FLUTTER.0 / rate);
            // No wear, no delay: the swing is all on the late side of the frame just written.
            let delay = 1.
                + wow * (1. + (self.wow * std::f32::consts::TAU).sin())
                + flutter * (1. + (self.flutter * std::f32::consts::TAU).sin());
            let tick = if unit_rand(&mut self.crackle) * 0.5 + 0.5 < chance {
                unit_rand(&mut self.crackle)
            } else {
                0.
            };
            let hum = unit_rand(&mut self.hiss) * hiss + self.ring.step(tick) * crackle * TICK;
            let dry = [clean(*a), clean(*b)];
            let mut out = [0f32; 2];
            for ch in 0..2 {
                self.lines[ch][self.at] = dry[ch];
                let back = delay.min(size as f32 - 2.);
                let pos = self.at as f32 - back;
                let pos = if pos < 0. { pos + size as f32 } else { pos };
                let (i, frac) = (pos as usize % size, pos - pos.floor());
                let (x0, x1) = (self.lines[ch][i], self.lines[ch][(i + 1) % size]);
                let mut y = x0 + (x1 - x0) * frac;
                if drive > 1. {
                    y = (y * drive).tanh() * level;
                }
                if !open {
                    for stage in self.low[ch].iter_mut() {
                        *stage += pole * (y - *stage);
                        y = *stage;
                    }
                }
                out[ch] = (dry[ch] + (y + hum - dry[ch]) * mix) * gain;
            }
            self.at = (self.at + 1) % size;
            *a = out[0];
            *b = out[1];
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Wow & Flutter bend the pitch; Saturation, Bandwidth and the noise are a worn tape or record.",
        ]))
    }
}

// ---- Vowel Filter ----

pub static VOWEL: Spec = Spec {
    name: "Rind Vowel Filter",
    word: "VOWEL FILTER",
    about: "Vowel filter after Loopcraft's, in the ML Studio look.",
    settings: &[
        setting("vowel", "Vowel", (0, 4000), 0),
        setting("res", "Resonance", (0, 1000), 500),
        setting("motion", "Motion", (0, 1000), 0),
        setting("rate", "Motion rate", (1, 2000), 50),
        setting("mix", "Mix", (0, 1000), 1000),
        output(),
    ],
    studio_settings: 6,
    version: None,
    any_version: false,
    fields: &[],
    tail: &[],
    size: wide(6),
    cards: &[
        card(0, "VOWEL"),
        card(1, "RESONANCE"),
        card(2, "MOTION"),
        card(3, "MOTION RATE"),
        card(4, "MIX"),
        card(5, "OUTPUT"),
    ],
    controls: &[
        knob(0, "vowel", false),
        knob(1, "res", false),
        knob(2, "motion", false),
        knob(3, "rate", false),
        knob(4, "mix", false),
        knob(5, "output", true),
    ],
    display: None,
    mark: mark(6),
    hint: None,
    labels: &[],
    text: vowel_text,
    parse: vowel_parse,
    sound: |_, _| unreachable!(),
    rings: false,
};
fn vowel_text(k: usize, v: i32) -> String {
    match k {
        0 => {
            let at = v.clamp(0, 4000);
            let (near, away) = (((at + 500) / 1000) as usize, (at - ((at + 500) / 1000) * 1000).abs());
            let name = ["A", "E", "I", "O", "U"][near.min(4)];
            if away < 50 { name.to_string() } else { format!("{name} {:+.1}", (at as f64 - near as f64 * 1000.) / 1000.) }
        }
        1 | 2 | 4 => percent(v),
        3 => hz100(v),
        5 => tenths(v),
        _ => String::new(),
    }
}
fn vowel_parse(k: usize, s: &str) -> Option<i32> {
    if k == 0 {
        if let Some(i) = ["A", "E", "I", "O", "U"].iter().position(|n| s.trim().eq_ignore_ascii_case(n)) {
            return Some(i as i32 * 1000);
        }
        return parse_with(&VOWEL, &[1000.; 6], k, s);
    }
    parse_with(&VOWEL, &[1000., 10., 10., 100., 10., 10.], k, s)
}
/// Formants of A, E, I, O, U (Peterson & Barney, 1952, men's averages), in Hz.
const VOWELS: [[f32; 3]; 5] = [
    [730., 1090., 2440.],
    [530., 1840., 2480.],
    [270., 2290., 3010.],
    [570., 840., 2410.],
    [300., 870., 2240.],
];
const FORMANT_LEVELS: [f32; 3] = [1., 0.6, 0.35];
fn formants(vowel: f32) -> [f32; 3] {
    let at = vowel.clamp(0., 4.);
    let from = (at as usize).min(3);
    let share = at - from as f32;
    std::array::from_fn(|n| VOWELS[from][n] * (VOWELS[from + 1][n] / VOWELS[from][n]).powf(share))
}
#[derive(Default)]
pub struct Vowel {
    rate: f32,
    bands: [[Band; 3]; 2],
    phase: f32,
    tick: u8,
}
impl Unit for Vowel {
    const SPEC: &'static Spec = &VOWEL;
    const ID: &'static str = "org.honeydew.ml-vowel-filter";
    const CLASS: [u8; 16] = *b"MLVowelFilter001";
    fn prepare(&mut self, rate: f32, p: &FxParams) {
        self.reset(p);
        self.rate = rate;
    }
    fn reset(&mut self, _: &FxParams) {
        let rate = self.rate;
        *self = Self::default();
        self.rate = rate;
    }
    fn audio(&mut self, l: &mut [f32], r: &mut [f32], p: &FxParams) {
        let rate = self.rate.max(8000.);
        let vowel = p.v(0) as f32 / 1000.;
        let res = p.v(1) as f32 / 1000.;
        let sweep = p.v(2) as f32 / 1000. * 2.;
        let lfo = p.v(3) as f32 / 100. / rate;
        let mix = p.v(4) as f32 / 1000.;
        let gain = db(p.v(5)) as f32;
        let q = 2. + res * 18.;
        let makeup = 2. + 2. * res;
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            self.phase = cycle(self.phase + lfo);
            if self.tick == 0 {
                let moved = vowel + sweep * (self.phase * std::f32::consts::TAU).sin();
                let hz = formants(moved);
                for side in self.bands.iter_mut() {
                    for (band, hz) in side.iter_mut().zip(hz) {
                        // Only the coefficients change: the filter's memory stays.
                        band.tune(hz, q, rate);
                    }
                }
            }
            self.tick = (self.tick + 1) % 16;
            let dry = [clean(*a), clean(*b)];
            let mut out = [0f32; 2];
            for ch in 0..2 {
                let mut wet = 0.;
                for (band, level) in self.bands[ch].iter_mut().zip(FORMANT_LEVELS) {
                    wet += band.step(dry[ch]) * level;
                }
                out[ch] = (dry[ch] + (wet * makeup - dry[ch]) * mix) * gain;
            }
            *a = out[0];
            *b = out[1];
        }
    }
    fn panel(_: Arc<FxParams>) -> Arc<dyn Extension> {
        Arc::new(Notes(&[
            "Three band-passes on the formants of a vowel. Vowel runs A, E, I, O, U; Motion sweeps it with an LFO.",
        ]))
    }
}
