//! Shared docs / kittest harness helpers.

use egui::os::OperatingSystem;
use egui_kittest::Harness;
use sqyre_app::{theme, SqyreApp};
use sqyre_ui::settings::SettingsUi;

pub fn build_docs_harness(
    size: [f32; 2],
    mut setup: impl FnMut(&mut SqyreApp),
) -> Harness<'static, SqyreApp> {
    // Isolate the data dir: app paths (create-macro → db.yaml, mark_site →
    // last_site.txt) would otherwise hit the real ~/.sqyre — both a real-file
    // leak and an ordering flake (db write ENOENTs when the dir isn't there
    // yet). `keep` leaks the unique dir for the rest of the process so the
    // process-global overrides stay valid through `Harness::run`.
    let dir = tempfile::tempdir().unwrap().keep();
    // Settings saves re-apply the (empty) docs `sqyre_dir`, clearing the override
    // and falling back to home. A temp home also keeps `~/.config/sqyre` (the
    // data-dir pointer and instance lock) off the real profile. OnceLock — first
    // harness wins.
    sqyre_persist::set_home_dir(dir.join("home"));
    sqyre_persist::set_sqyre_dir_override(Some(dir.clone()));
    sqyre_persist::initialize_directories().unwrap();
    sqyre_ports::set_log_dir(Some(dir));
    let mut app = SqyreApp::for_tests();
    setup(&mut app);
    let settings = app.test_settings().clone();
    Harness::builder()
        .with_size(size)
        .with_os(OperatingSystem::Nix)
        .wgpu()
        .build_eframe(move |cc| {
            sqyre_ui::theme::install_fonts(&cc.egui_ctx, settings.ui.ui_font_family);
            SettingsUi::apply_appearance(&cc.egui_ctx, &settings);
            theme::apply(&cc.egui_ctx);
            app
        })
}
