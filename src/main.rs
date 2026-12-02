use std::process::ExitCode;

use clap::Parser;
use miette::Report;
use winesmith::cli::Cli;
use winesmith::commands;

fn main() -> ExitCode {
    let cli = Cli::parse();

    match commands::dispatch(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let code = err.exit_code();
            if !matches!(err, winesmith::error::WinesmithError::ChildExit { .. }) {
                eprintln!("{:?}", Report::new(err));
            }
            ExitCode::from(code)
        }
    }
}
