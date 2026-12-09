//! Sqyre desktop / Android shell: eframe app, native wiring, and platform
//! services. Screens live in `sqyre-ui`; this crate owns state and wiring.

#[cfg(any(all(target_os = "android", feature = "native-runtime"), test))]
mod android;
mod app;
mod hotkeys;
#[cfg(feature = "native-runtime")]
mod native;
mod overlay;
#[cfg(feature = "native-runtime")]
mod permissions;
mod services;
mod shell;
mod startup;
#[cfg(test)]
mod test_scaffolding;

pub use startup::cli::handle_cli_args;

/// Launch the desktop shell (single-instance lock, tray, fonts).
pub fn run() -> eframe::Result<()> {
    startup::launch::run_with(startup::launch::native_options())
}

/// Android entry point, called by `android-activity` on its main thread.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Some(home) = app.internal_data_path() {
        sqyre_persist::set_home_dir(home);
    }
    let mut options = startup::launch::native_options();
    options.android_app = Some(app);
    if let Err(e) = startup::launch::run_with(options) {
        sqyre_ui::host::log::warn(format!("eframe exited with error: {e}"));
    }
}
