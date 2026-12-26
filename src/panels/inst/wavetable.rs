//! The Wavetable panel (type 1200), card 7.0 U. Three tabs: OSC, FILTER and ENVELOPE.

use crate::panels::build::*;

pub fn panel() -> Option<Panel> {
    Some(Panel::new(vstack([
        tabs(0, "OSC \u{b7} FILTER \u{b7} ENVELOPE").h(Size::U(1.25)),
        hstack([
            v_slider(11000, "Table").p(1),
            v_slider(12000, "Position").p(2),
            v_slider(13000, "LFO Rate").p(3),
            v_slider(14000, "LFO Depth").p(4),
            v_slider(15000, "Unison").p(5),
            v_slider(16000, "Detune").p(6),
            v_slider(17000, "Spread").p(7),
        ])
        .show(Show::Tab(0)),
        hstack([
            v_slider(21000, "Cutoff").p(8),
            v_slider(22000, "Resonance").p(9),
        ])
        .show(Show::Tab(1)),
        hstack([
            v_slider(31000, "Attack").p(10),
            v_slider(32000, "Decay").p(11),
            v_slider(33000, "Sustain").p(12),
            v_slider(34000, "Release").p(13),
        ])
        .show(Show::Tab(2)),
    ])))
}

#[cfg(test)]
const STRIP: Row = row(
    0,
    Widget::Tabs,
    "OSC \u{b7} FILTER \u{b7} ENVELOPE",
    [0.0, 0.0, 16.96, 1.25],
)
.h(Size::U(1.25));

/// The layout this panel defines: there is no original to match, so the cases transcribe its own rects.
#[cfg(test)]
pub const REFERENCE: Reference = Reference {
    size: [16.96, 4.99],
    settings: &[],
    cases: &[
        Case {
            name: "OSC",
            tab: 0,
            rows: &[
                STRIP,
                row(11000, Widget::VSlider, "Table", [0.00, 1.25, 2.42, 3.74]).p(1),
                row(12000, Widget::VSlider, "Position", [2.42, 1.25, 2.43, 3.74]).p(2),
                row(13000, Widget::VSlider, "LFO Rate", [4.85, 1.25, 2.42, 3.74]).p(3),
                row(
                    14000,
                    Widget::VSlider,
                    "LFO Depth",
                    [7.27, 1.25, 2.42, 3.74],
                )
                .p(4),
                row(15000, Widget::VSlider, "Unison", [9.69, 1.25, 2.42, 3.74]).p(5),
                row(16000, Widget::VSlider, "Detune", [12.11, 1.25, 2.43, 3.74]).p(6),
                row(17000, Widget::VSlider, "Spread", [14.54, 1.25, 2.42, 3.74]).p(7),
            ],
            ..Case::DEFAULT
        },
        Case {
            name: "FILTER",
            tab: 1,
            rows: &[
                STRIP,
                row(21000, Widget::VSlider, "Cutoff", [0.00, 1.25, 8.48, 3.74]).p(8),
                row(
                    22000,
                    Widget::VSlider,
                    "Resonance",
                    [8.48, 1.25, 8.48, 3.74],
                )
                .p(9),
            ],
            ..Case::DEFAULT
        },
        Case {
            name: "ENVELOPE",
            tab: 2,
            rows: &[
                STRIP,
                row(31000, Widget::VSlider, "Attack", [0.00, 1.25, 4.24, 3.74]).p(10),
                row(32000, Widget::VSlider, "Decay", [4.24, 1.25, 4.24, 3.74]).p(11),
                row(33000, Widget::VSlider, "Sustain", [8.48, 1.25, 4.24, 3.74]).p(12),
                row(34000, Widget::VSlider, "Release", [12.72, 1.25, 4.24, 3.74]).p(13),
            ],
            ..Case::DEFAULT
        },
    ],
};
