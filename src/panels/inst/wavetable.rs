//! The Wavetable panel (type 1200), card 7.0 U. Three tabs: OSC, LFO and ENVELOPE.

use crate::panels::build::*;

pub fn panel() -> Option<Panel> {
    Some(Panel::new(vstack([
        tabs(0, "OSC \u{b7} LFO \u{b7} ENVELOPE").h(Size::U(1.25)),
        hstack([
            v_slider(11000, "Table").p(1),
            v_slider(12000, "Position").p(2),
            v_slider(13000, "Unison").p(3),
            v_slider(14000, "Detune").p(4),
            v_slider(15000, "Spread").p(5),
            v_slider(16000, "Level").p(12),
        ])
        .show(Show::Tab(0)),
        hstack([
            v_slider(21000, "Rate").p(6),
            v_slider(22000, "Depth").p(7),
        ])
        .show(Show::Tab(1)),
        hstack([
            v_slider(31000, "Attack").p(8),
            v_slider(32000, "Decay").p(9),
            v_slider(33000, "Sustain").p(10),
            v_slider(34000, "Release").p(11),
        ])
        .show(Show::Tab(2)),
    ])))
}

/// No transcribed cases: the panel is new to this app, so there is no original to match.
#[cfg(test)]
pub const REFERENCE: Reference = Reference::new([16.96, 4.99]);
