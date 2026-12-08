use std::process::ExitCode;

use miette::Report;
use winesmith::cli::{Cli, ParseOutcome};
use winesmith::{commands, easter, term};

fn main() -> ExitCode {
    match Cli::parse_strict_outcome() {
        ParseOutcome::VersionRequested => {
            println!("{}", easter::render_version(term::stdout_color_support()));
            ExitCode::SUCCESS
        }
        ParseOutcome::ErrorReported(code) => ExitCode::from(code),
        ParseOutcome::Command(cli) => {
            let quiet = cli.quiet;
            match commands::dispatch(cli) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    let code = err.exit_code();
                    let nostalgic = easter::extract_nostalgic_from_error(&err);
                    if !matches!(err, winesmith::error::WinesmithError::ChildExit { .. }) {
                        eprintln!("{:?}", Report::new(err));
                    }
                    if let Some(val) = nostalgic {
                        easter::maybe_emit_nostalgic_hint(&val, quiet);
                    }
                    ExitCode::from(code)
                }
            }
        }
    }
}
