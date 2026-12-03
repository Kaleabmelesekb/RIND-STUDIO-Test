//! Not a check: the running app's look, rendered in software to PNGs, so it can be looked at (and compared with the
//! design) without a phone. `SHOT_DIR=<dir> cargo test --lib render_screens -- --ignored`; the `Screenshots` workflow
//! runs it and uploads the images.

use std::path::Path;

use super::*;
use crate::content::demo_songs;
use crate::ui::screenshot::write_png;
use crate::ui::split::DockTab;
use crate::ui::views::View;

fn shoot(rig: &mut Rig, dir: &Path, name: &str) {
    for _ in 0..6 {
        rig.frame(vec![]);
    }
    let (w, h) = (rig.screen.x as usize, rig.screen.y as usize);
    let rgb = rig.textures.paint(&rig.ctx, &rig.out, w, h);
    write_png(&dir.join(format!("{name}.png")), &rgb, w, h);
}

#[test]
#[ignore]
fn render_screens() {
    let dir = std::path::PathBuf::from(std::env::var("SHOT_DIR").expect("set SHOT_DIR"));
    std::fs::create_dir_all(&dir).expect("the folder");
    crate::ui::tokens::screenshots::set(true);

    let mut rig = Rig::new();
    let (_, bytes) = demo_songs().remove(0);
    let song = crate::flm::read(&bytes).expect("the demo song");
    let files = without_factory(ProjectFiles::with_provider(Box::new(MemFiles::default())));
    rig.app = HoneydewApp {
        files,
        ..HoneydewApp::with_song(song)
    };
    rig.frame(vec![]);
    rig.app.navigate(Nav::Close);

    shoot(&mut rig, &dir, "1-playlist");

    rig.app.main_screen.dock = DockTab::Devices;
    rig.app.main_screen.dock_open = true;
    shoot(&mut rig, &dir, "2-dock-devices");

    rig.app.main_screen.dock = DockTab::Mixer;
    shoot(&mut rig, &dir, "3-dock-mixer");

    rig.app.main_screen.dock = DockTab::Clip;
    rig.app.navigate(Nav::Edit(rig.app.selected_channel));
    shoot(&mut rig, &dir, "4-dock-clip");

    // Full screen, as the dock header's chip does it.
    rig.app.main_screen.dock = DockTab::Mixer;
    rig.app.main_screen.dock_full = true;
    rig.app.main_screen.panel_hidden = true;
    rig.app.main_screen.split.target = 0.0;
    shoot(&mut rig, &dir, "6-dock-full");
    rig.app.main_screen.close_dock();

    // A synth's devices, the dock half way up.
    let synth = rig
        .app
        .song
        .channels
        .iter()
        .position(|c| c.name == "Glass Tines")
        .expect("the demo's synth");
    rig.app.selected_channel = synth;
    rig.app.main_screen.dock = DockTab::Devices;
    rig.app.main_screen.dock_open = true;
    rig.app.main_screen.panel_hidden = false;
    rig.app.main_screen.dock_full = false;
    rig.app.main_screen.split.target = 0.5;
    shoot(&mut rig, &dir, "7-devices-synth");
    rig.app.main_screen.dock_full = true;
    rig.app.main_screen.panel_hidden = true;
    rig.app.main_screen.split.target = 0.0;
    shoot(&mut rig, &dir, "8-devices-synth-full");
    rig.app.main_screen.close_dock();

    // A device chain of mixed kinds: Honeydew's own effects and built-in Lemon plugins, side by side.
    let sub = rig
        .app
        .song
        .channels
        .iter()
        .position(|c| c.name == "Velvet Sub")
        .expect("the demo's bass");
    for type_id in [3, 4, 6, 12] {
        rig.app.song.channels[sub].rack.add(type_id);
    }
    for plugin in crate::plugins::builtin::all()
        .iter()
        .filter(|b| b.desc.kind == os_host::Kind::Effect)
        .take(3)
    {
        let id = rig.app.song.channels[sub]
            .rack
            .add(crate::song::plugin::PLUGIN_EFFECT);
        let module = rig.app.song.channels[sub].rack.get_mut(id).unwrap();
        module.file.plugin = Some(Box::new(crate::song::plugin::PluginRef {
            format: "clap".into(),
            id: plugin.desc.id.clone(),
            name: plugin.name.into(),
            ..Default::default()
        }));
    }
    rig.app.selected_channel = sub;
    rig.app.main_screen.dock = DockTab::Devices;
    rig.app.main_screen.dock_open = true;
    rig.app.main_screen.dock_full = true;
    rig.app.main_screen.panel_hidden = true;
    rig.app.main_screen.split.target = 0.0;
    shoot(&mut rig, &dir, "15-chain");
    // The whole chain in view at once: a very wide screen.
    rig.screen = egui::vec2(4800.0, 540.0);
    shoot(&mut rig, &dir, "16-chain-wide");
    rig.screen = egui::vec2(1170.0, 540.0);
    rig.app.main_screen.dock_full = false;
    rig.app.main_screen.panel_hidden = false;
    rig.app.main_screen.split.target = 0.5;
    rig.app.selected_channel = synth;
    rig.app.main_screen.close_dock();

    // The synth's piano roll with the clip inspector, half way up and full.
    rig.app.main_screen.dock = DockTab::Clip;
    rig.app.main_screen.dock_full = false;
    rig.app.main_screen.panel_hidden = false;
    rig.app.navigate(Nav::Edit(synth));
    shoot(&mut rig, &dir, "9-dock-roll");
    rig.app.main_screen.dock_full = true;
    rig.app.main_screen.panel_hidden = true;
    rig.app.main_screen.split.target = 0.0;
    shoot(&mut rig, &dir, "10-roll-full");

    rig.app.navigate(Nav::Collapse);
    rig.app.main_screen.dock_open = false;
    rig.app.navigate(Nav::Show(View::Mixer));
    shoot(&mut rig, &dir, "5-mixer");

    // A phone held sideways (the smaller ones): the top bar drops what it can do without.
    rig.screen = egui::vec2(780.0, 360.0);
    rig.app.navigate(Nav::Show(View::Playlist));
    shoot(&mut rig, &dir, "11-phone");

    // The Classic theme: the hardware-style look on the same layout.
    rig.screen = egui::vec2(1170.0, 540.0);
    rig.app.settings.theme = crate::theme::CLASSIC_THEME_ID as _;
    rig.app.navigate(Nav::Show(View::Playlist));
    shoot(&mut rig, &dir, "12-classic-playlist");
    rig.app.navigate(Nav::Show(View::Mixer));
    shoot(&mut rig, &dir, "13-classic-mixer");
    rig.app.navigate(Nav::Show(View::Playlist));
    rig.app.main_screen.dock = DockTab::Clip;
    rig.app.main_screen.dock_full = false;
    rig.app.main_screen.split.target = 0.5;
    rig.app.navigate(Nav::Edit(synth));
    shoot(&mut rig, &dir, "14-classic-roll");
    rig.app.settings.theme = 0;
    rig.frame(vec![]);

    crate::ui::tokens::screenshots::set(false);
    crate::ui::tokens::set_classic(false);
}
