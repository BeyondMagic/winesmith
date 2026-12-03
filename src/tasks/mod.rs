pub mod guards;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::commands::exec::PreparedRuntime;
use crate::config::schema::{ResolvedConfig, TaskSpec, TaskStep};
use crate::config::template::{TemplateEngine, expand_tilde, normalize_lexical};
use crate::error::{Result, WinesmithError};
use crate::exec::{ExecOptions, WineCommandBody, run_in_wine};

/// Runtime context backing task execution: either a live Wine/Proton runtime or lexical paths
/// for pure-host task graphs that do not require Wine provisioning.
pub enum TaskRuntime<'a> {
    Wine(&'a PreparedRuntime),
    HostOnly {
        prefix_dir: PathBuf,
        prefix_drive_c: PathBuf,
    },
}

impl TaskRuntime<'_> {
    fn prefix_dir(&self) -> &Path {
        match self {
            Self::Wine(rt) => &rt.prefix.location.dir,
            Self::HostOnly { prefix_dir, .. } => prefix_dir,
        }
    }

    fn prefix_drive_c(&self) -> &Path {
        match self {
            Self::Wine(rt) => &rt.prefix.drive_c,
            Self::HostOnly { prefix_drive_c, .. } => prefix_drive_c,
        }
    }
}

/// Execution flags governing task runner diagnostics.
#[derive(Debug, Default, Clone, Copy)]
pub struct TaskRunOptions {
    pub verbose: bool,
    pub quiet: bool,
}

/// Topologically resolves `root_task` and its transitive `depends` graph into execution order,
/// deduplicating diamond dependencies and reporting unknown tasks or cycles cleanly.
pub fn resolve_task_dag(
    tasks: &BTreeMap<String, TaskSpec>,
    root_task: &str,
) -> Result<Vec<String>> {
    if !tasks.contains_key(root_task) {
        return Err(unknown_task_error(tasks, root_task));
    }

    let mut order = Vec::new();
    let mut visited = BTreeSet::new();
    let mut stack = Vec::new();

    visit_task(tasks, root_task, &mut stack, &mut visited, &mut order)?;
    Ok(order)
}

fn visit_task(
    tasks: &BTreeMap<String, TaskSpec>,
    current: &str,
    stack: &mut Vec<String>,
    visited: &mut BTreeSet<String>,
    order: &mut Vec<String>,
) -> Result<()> {
    if visited.contains(current) {
        return Ok(());
    }

    if let Some(pos) = stack.iter().position(|n| n == current) {
        let mut cycle: Vec<&str> = stack[pos..].iter().map(String::as_str).collect();
        cycle.push(current);
        return Err(WinesmithError::validation(
            PathBuf::from("winesmith.toml"),
            None,
            None,
            format!("cyclic task dependency detected: {}", cycle.join(" -> ")),
            "dependency cycle",
            Some("Break the cycle in `[tasks.<name>].depends`.".to_string()),
        ));
    }

    let Some(spec) = tasks.get(current) else {
        return Err(unknown_task_error(tasks, current));
    };

    stack.push(current.to_string());
    for dep in &spec.depends {
        visit_task(tasks, dep, stack, visited, order)?;
    }
    stack.pop();

    visited.insert(current.to_string());
    order.push(current.to_string());
    Ok(())
}

fn unknown_task_error(tasks: &BTreeMap<String, TaskSpec>, name: &str) -> WinesmithError {
    let help = if tasks.is_empty() {
        "No `[tasks.<name>]` sections are declared in winesmith.toml.".to_string()
    } else {
        let names: Vec<&str> = tasks.keys().map(String::as_str).collect();
        format!("Available tasks: {}", names.join(", "))
    };
    WinesmithError::UnknownTask {
        task: name.to_string(),
        help,
    }
}

/// Returns `true` if any task in `order` contains at least one Wine execution step.
pub fn dag_requires_wine(tasks: &BTreeMap<String, TaskSpec>, order: &[String]) -> bool {
    order.iter().any(|name| {
        tasks.get(name).is_some_and(|spec| {
            spec.normalized_steps()
                .iter()
                .any(|step| matches!(step, TaskStep::Wine { .. }))
        })
    })
}

/// Executes every task in `order` sequentially, enforcing `forbid_running` guards, rendering
/// MiniJinja templates, and running Wine and Linux Host steps with task-scoped `env` and `cwd`.
pub fn execute_task_dag(
    config: &ResolvedConfig,
    runtime: &TaskRuntime<'_>,
    order: &[String],
    opts: TaskRunOptions,
) -> Result<()> {
    let engine = TemplateEngine::from_config(config, Some(runtime.prefix_drive_c()));

    for task_name in order {
        let Some(task) = config.tasks.get(task_name) else {
            return Err(unknown_task_error(&config.tasks, task_name));
        };

        guards::check_forbid_running(&task.forbid_running)?;

        let task_env = render_task_env(&engine, task_name, &task.env)?;
        let task_cwd = resolve_task_cwd(&engine, config, task_name, task.cwd.as_deref())?;
        let display = task.display.unwrap_or(config.windows.display);
        let steps = task.normalized_steps();

        if opts.verbose {
            eprintln!(
                "[winesmith] Running task `{task_name}` ({} step(s))",
                steps.len()
            );
        }

        for (idx, step) in steps.iter().enumerate() {
            match step {
                TaskStep::Wine { wine } => {
                    let rendered =
                        engine.render(&format!("tasks.{task_name}.step[{idx}].wine"), wine)?;
                    if opts.verbose {
                        eprintln!("[winesmith] [{task_name}] wine> {rendered}");
                    }
                    let TaskRuntime::Wine(rt) = runtime else {
                        return Err(WinesmithError::PrefixProvision {
                            prefix: runtime.prefix_dir().to_path_buf(),
                            reason: format!(
                                "task `{task_name}` requires a Wine runtime, but only host mode was prepared"
                            ),
                            help: None,
                        });
                    };

                    let exec_opts = ExecOptions {
                        config,
                        runner: &rt.runner,
                        prefix: &rt.prefix,
                        cwd: &task_cwd,
                        display,
                        extra_env: task_env.clone(),
                        extra_path_entries: Vec::new(),
                        translate_paths: false,
                        verbose: opts.verbose,
                        quiet: opts.quiet,
                    };
                    run_in_wine(&exec_opts, &WineCommandBody::RawCommand(rendered))?;
                }
                TaskStep::Host { host } => {
                    let rendered =
                        engine.render(&format!("tasks.{task_name}.step[{idx}].host"), host)?;
                    if opts.verbose {
                        eprintln!("[winesmith] [{task_name}] host> {rendered}");
                    }
                    let host_env = build_host_env(config, runtime, &task_env);
                    run_host_step(&task_cwd, &rendered, &host_env)?;
                }
            }
        }
    }

    Ok(())
}

fn render_task_env(
    engine: &TemplateEngine,
    task_name: &str,
    raw_env: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    let mut rendered = BTreeMap::new();
    for (k, v) in raw_env {
        let val = engine.render(&format!("tasks.{task_name}.env.{k}"), v)?;
        rendered.insert(k.clone(), val);
    }
    Ok(rendered)
}

fn resolve_task_cwd(
    engine: &TemplateEngine,
    config: &ResolvedConfig,
    task_name: &str,
    raw_cwd: Option<&str>,
) -> Result<PathBuf> {
    let Some(tpl) = raw_cwd else {
        return Ok(config.project_root.clone());
    };
    let rendered = engine.render(&format!("tasks.{task_name}.cwd"), tpl)?;
    let trimmed = rendered.trim();
    if trimmed.is_empty() {
        return Ok(config.project_root.clone());
    }
    let expanded = expand_tilde(trimmed);
    let abs = if expanded.is_absolute() {
        normalize_lexical(&expanded)
    } else {
        normalize_lexical(&config.project_root.join(expanded))
    };
    Ok(abs)
}

fn build_host_env(
    config: &ResolvedConfig,
    runtime: &TaskRuntime<'_>,
    task_env: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut env = config.env.clone();
    env.extend(task_env.iter().map(|(k, v)| (k.clone(), v.clone())));
    env.insert(
        "WINESMITH_PROJECT_ROOT".to_string(),
        config.project_root.display().to_string(),
    );
    env.insert(
        "WINESMITH_PREFIX_DIR".to_string(),
        runtime.prefix_dir().display().to_string(),
    );
    env.insert(
        "WINESMITH_PREFIX_DRIVE_C".to_string(),
        runtime.prefix_drive_c().display().to_string(),
    );
    if let Some(target) = &config.target {
        env.insert("WINESMITH_TARGET".to_string(), target.clone());
    }
    env
}

fn run_host_step(cwd: &Path, command: &str, env_vars: &BTreeMap<String, String>) -> Result<()> {
    let status = Command::new("/bin/sh")
        .args(["-eu", "-c", command])
        .current_dir(cwd)
        .envs(env_vars)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|source| WinesmithError::Io {
            action: "executing host task step".to_string(),
            path: PathBuf::from("/bin/sh"),
            source,
        })?;

    if status.success() {
        Ok(())
    } else {
        let code = u8::try_from(status.code().unwrap_or(1).clamp(1, 255)).unwrap_or(1);
        Err(WinesmithError::ChildExit { code })
    }
}
