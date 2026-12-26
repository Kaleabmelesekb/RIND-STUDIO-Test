// SPDX-License-Identifier: GPL-3.0-or-later
pub use ml_small_fx::tape::LemonTape;
#[cfg(not(feature = "linked"))]
use nih_plug::prelude::*;
#[cfg(not(feature = "linked"))]
nih_export_clap!(LemonTape);
#[cfg(not(feature = "linked"))]
nih_export_vst3!(LemonTape);
os_plugkit::linked_clap_entry!(LemonTape);
