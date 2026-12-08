pub mod completions;
pub mod doctor;
pub mod env;
pub mod exec;
pub mod init;
pub mod run;
pub mod runner;
pub mod setup;
pub mod shell;

use serde::Serialize;

use crate::cli::{Cli, Command, ConfigArgs, TasksArgs};
use crate::config::{CliOverrides, LoadOptions, load};
use crate::easter::{self, SecretCommand};
use crate::error::{Result, WinesmithError};

/// Dispatches the parsed CLI command to its handler.
pub fn dispatch(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Config(args) => run_config(cli.manifest_path, &args),
        Command::Tasks(args) => run_tasks(cli.manifest_path, &args),
        Command::Init(args) => init::run(&args, cli.quiet),
        Command::Setup(args) => {
            setup::run(cli.manifest_path.as_deref(), &args, cli.verbose, cli.quiet)
        }
        Command::Run(args) => run::run(cli.manifest_path.as_deref(), &args, cli.verbose, cli.quiet),
        Command::Exec(args) => exec::run(cli.manifest_path, &args, cli.verbose, cli.quiet),
        Command::Shell(args) => shell::run(cli.manifest_path, &args, cli.verbose, cli.quiet),
        Command::Doctor(args) => doctor::run(cli.manifest_path.as_deref(), &args, cli.quiet),
        Command::Env(args) => env::run(cli.manifest_path, &args, cli.quiet),
        Command::Runner(args) => runner::run(&args, cli.quiet),
        Command::Completions(args) => completions::run_completions(&args, cli.quiet),
        Command::Complete(args) => completions::run_complete(cli.manifest_path.as_deref(), &args),
        Command::Vintage => easter::run_secret(SecretCommand::Vintage),
        Command::Toast => easter::run_secret(SecretCommand::Toast),
        Command::Anvil => easter::run_secret(SecretCommand::Anvil),
    }
}

fn run_config(manifest_path: Option<std::path::PathBuf>, args: &ConfigArgs) -> Result<()> {
    let options = LoadOptions::from_process(manifest_path, CliOverrides::from(&args.overrides))?;
    let resolved = load(&options)?;

    if args.json {
        let json = serde_json::to_string_pretty(&resolved).map_err(|err| WinesmithError::Io {
            action: "serializing config JSON".to_string(),
            path: resolved.manifest_path.clone(),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{json}");
        return Ok(());
    }

    println!("Project:   {}", resolved.project_name);
    println!("Manifest:  {}", resolved.manifest_path.display());
    if let Some(local) = &resolved.local_manifest_path {
        println!("Local:     {}", local.display());
    }
    println!("Lockfile:  {}", resolved.lockfile_path.display());
    if let Some(target) = &resolved.target {
        println!("Target:    {target}");
    }
    println!(
        "Windows:   {} ({}, display={}, wineserver_persist={}s)",
        resolved.windows.version,
        resolved.windows.arch,
        resolved.windows.display,
        resolved.windows.wineserver_persist_secs
    );
    let runner_detail = resolved
        .runner
        .version
        .as_deref()
        .or_else(|| resolved.runner.path.as_deref().and_then(|p| p.to_str()))
        .unwrap_or("auto");
    println!("Runner:    {} ({runner_detail})", resolved.runner.kind);
    println!(
        "Prefix:    mode={}{}",
        resolved.prefix.mode,
        resolved
            .prefix
            .name
            .as_deref()
            .map_or_else(String::new, |n| format!(", name={n}"))
    );
    if !resolved.available_targets.is_empty() {
        println!("Targets:   {}", resolved.available_targets.join(", "));
    }
    Ok(())
}

#[derive(Debug, Serialize)]
struct TaskRow {
    name: String,
    description: String,
    depends: Vec<String>,
    steps: usize,
    has_guards: bool,
}

fn run_tasks(manifest_path: Option<std::path::PathBuf>, args: &TasksArgs) -> Result<()> {
    let cli = CliOverrides {
        target: args.target.clone(),
        ..CliOverrides::default()
    };
    let options = LoadOptions::from_process(manifest_path, cli)?;
    let resolved = load(&options)?;

    let rows: Vec<TaskRow> = resolved
        .tasks
        .iter()
        .map(|(name, spec)| TaskRow {
            name: name.clone(),
            description: spec.description.clone().unwrap_or_default(),
            depends: spec.depends.clone(),
            steps: spec.normalized_steps().len(),
            has_guards: !spec.forbid_running.is_empty(),
        })
        .collect();

    if args.json {
        let json = serde_json::to_string_pretty(&rows).map_err(|err| WinesmithError::Io {
            action: "serializing tasks JSON".to_string(),
            path: resolved.manifest_path.clone(),
            source: std::io::Error::other(err.to_string()),
        })?;
        println!("{json}");
        return Ok(());
    }

    if rows.is_empty() {
        println!("No tasks declared in {}.", resolved.manifest_path.display());
        return Ok(());
    }

    for row in &rows {
        if row.description.is_empty() {
            println!("{}", row.name);
        } else {
            println!("{:<18} {}", row.name, row.description);
        }
    }
    Ok(())
}
