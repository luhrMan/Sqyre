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
    let data_dir = match home.data_dir() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("Sqyre: could not resolve the data directory: {error}");
            return ExitCode::FAILURE;
        }
    };
    let app = match sqyre_app::SqyreApp::load(&data_dir) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Sqyre: could not start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let options = ShellOptions {
        app_id: "com.sqyre.app",
        ..ShellOptions::default()
    };
    match sqyre_ui::run(options, app) {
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
            println!("{}", env!("CARGO_PKG_VERSION"));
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
