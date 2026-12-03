use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::{CompleteArgs, CompletionShell, CompletionsArgs, CompletionsCommand};
use crate::completions::{
    complete_candidates, default_nushell_autoload_path, generate_nushell_script,
};
use crate::error::{Result, WinesmithError};

/// Executes `winesmith completions <nu | install nu [--path <FILE>]>`.
pub fn run_completions(args: &CompletionsArgs, quiet: bool) -> Result<()> {
    match &args.action {
        CompletionsCommand::Nu => {
            print!("{}", generate_nushell_script());
            Ok(())
        }
        CompletionsCommand::Install { shell, path } => match shell {
            CompletionShell::Nu => install_nushell_completions(path.as_deref(), quiet),
        },
    }
}

/// Executes hidden `winesmith __complete <kind>` returning fast JSON `{value, description}` items.
pub fn run_complete(manifest_path: Option<&Path>, args: &CompleteArgs) -> Result<()> {
    let items = complete_candidates(args.kind, manifest_path);
    let json = serde_json::to_string(&items).map_err(|err| WinesmithError::Io {
        action: "serializing completion items JSON".to_string(),
        path: PathBuf::from("<stdout>"),
        source: std::io::Error::other(err.to_string()),
    })?;
    println!("{json}");
    Ok(())
}

fn install_nushell_completions(explicit_path: Option<&Path>, quiet: bool) -> Result<()> {
    let dest = match explicit_path {
        Some(p) => p.to_path_buf(),
        None => default_nushell_autoload_path()?,
    };

    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| WinesmithError::Io {
            action: "creating Nushell autoload directory".to_string(),
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let tmp_path = dest.with_extension(format!("nu.tmp-{}", std::process::id()));
    let script = generate_nushell_script();
    fs::write(&tmp_path, script).map_err(|source| WinesmithError::Io {
        action: "writing temporary Nushell completion script".to_string(),
        path: tmp_path.clone(),
        source,
    })?;
    fs::rename(&tmp_path, &dest).map_err(|source| {
        let _ = fs::remove_file(&tmp_path);
        WinesmithError::Io {
            action: "installing Nushell completion script".to_string(),
            path: dest.clone(),
            source,
        }
    })?;

    if !quiet {
        println!("Installed Nushell completions to {}", dest.display());
        println!(
            "Restart Nushell or run `source {}` to load it immediately.",
            dest.display()
        );
    }

    Ok(())
}
