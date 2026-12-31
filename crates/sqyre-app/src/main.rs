// Release builds open no console window on Windows; debug keeps one for stderr.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use sqyre_persist::Home;
use sqyre_ui::ShellOptions;
use std::process::ExitCode;

fn main() -> ExitCode {
    if handle_cli_args() {
        return ExitCode::SUCCESS;
    }
    // Before the first window, tray icon or capture: it cannot change after.
    sqyre_capture::enable_per_monitor_dpi_v2();
    let home = match Home::from_env() {
        Ok(home) => home,
        Err(error) => {
            eprintln!("Sqyre: could not find your home directory: {error}");
            return ExitCode::FAILURE;
        }
    };
    // Held until the app has ended.
    let lock = match home.config_dir().lock_instance() {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            eprintln!("Sqyre is already running");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("Sqyre: could not tell whether it is already running: {error}");
            return ExitCode::FAILURE;
        }
    };
    let data_dir = match home.data_dir() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("Sqyre: could not resolve the data directory: {error}");
            return ExitCode::FAILURE;
        }
    };
    sqyre_ports::diag::start(data_dir.logs());
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    sqyre_update::cleanup_stale_update();
    sqyre_capture::set_portal_token_file(data_dir.portal_token_file());
    // Before the first portal call, which fixes the name its dialogs show.
    sqyre_capture::claim_app_id(sqyre_domain::APP_ID);
    let app = match sqyre_app::SqyreApp::load(&data_dir) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Sqyre: could not start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let options = ShellOptions {
        app_id: sqyre_domain::APP_ID,
        #[cfg(target_os = "linux")]
        appimage: sqyre_update::appimage_path(),
        #[cfg(target_os = "linux")]
        on_x11_window: Some(|window| sqyre_capture::set_wm_class(window, sqyre_domain::APP_ID)),
        ..ShellOptions::default()
    };
    let after_quit = app.after_quit();
    let ended = sqyre_ui::run(options, app);
    // Or the updated Sqyre would find this one running.
    drop(lock);
    let start = after_quit.lock().take();
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if let Some(start) = &start {
        if let Err(error) = sqyre_update::restart(start) {
            eprintln!("Sqyre: could not start the update: {error}");
            return ExitCode::FAILURE;
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let _ = start;
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Sqyre: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `--version` / `--help` before the GUI starts. Returns true when the
/// process should exit without opening a window.
fn handle_cli_args() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        sqyre_capture::attach_parent_console();
    }
    handle_cli_args_from(&args)
}

fn handle_cli_args_from(args: &[String]) -> bool {
    let Some(arg) = args.first().map(String::as_str) else {
        return false;
    };
    match arg {
        "--version" | "-V" => {
            println!("{}", sqyre_app::VERSION);
            true
        }
        "--help" | "-h" => {
            println!("Sqyre — desktop macro automation");
            println!("Usage: sqyre [--version | --help]");
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::handle_cli_args_from;

    #[test]
    fn version_and_help_are_consumed() {
        assert!(handle_cli_args_from(&["--version".into()]));
        assert!(handle_cli_args_from(&["-V".into()]));
        assert!(handle_cli_args_from(&["--help".into()]));
        assert!(handle_cli_args_from(&["-h".into()]));
        assert!(!handle_cli_args_from(&[]));
        assert!(!handle_cli_args_from(&["--unknown".into()]));
    }
}
