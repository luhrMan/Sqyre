//! `--version` / `--help` handling before the GUI starts.

/// Handle `--version` / `--help` before starting the GUI.
///
/// Returns `true` when the process should exit without opening a window.
pub fn handle_cli_args() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    handle_cli_args_from(&args)
}

/// Parse CLI flags (tests pass argv without `argv[0]`).
pub(crate) fn handle_cli_args_from(args: &[String]) -> bool {
    let Some(arg) = args.first().map(String::as_str) else {
        return false;
    };
    match arg {
        "--version" | "-V" => {
            println!("{}", crate::services::update::SQYRE_VERSION);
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
