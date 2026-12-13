#![forbid(unsafe_code)]

use sqyre_next_persist::Home;
use sqyre_next_ui::ShellOptions;
use std::process::ExitCode;

fn main() -> ExitCode {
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
    let app = match sqyre_next_app::SqyreApp::load(&data_dir) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("Sqyre: could not start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let options = ShellOptions {
        app_id: "com.sqyre.next",
        ..ShellOptions::default()
    };
    match sqyre_next_ui::run(options, app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Sqyre: {error}");
            ExitCode::FAILURE
        }
    }
}
