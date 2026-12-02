use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use directories::BaseDirs;
use minijinja::{Environment, UndefinedBehavior, Value};

use crate::config::schema::ResolvedConfig;
use crate::error::{Result, WinesmithError};

/// Lexically normalizes `.` and `..` path components without requiring the path to exist on disk.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(comp.as_os_str());
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Expands a leading `~` or `~/` using the host user's home directory when available.
pub fn expand_tilde(input: &str) -> PathBuf {
    if input == "~" {
        if let Some(dirs) = BaseDirs::new() {
            return dirs.home_dir().to_path_buf();
        }
    } else if let Some(rest) = input.strip_prefix("~/")
        && let Some(dirs) = BaseDirs::new()
    {
        return dirs.home_dir().join(rest);
    }
    PathBuf::from(input)
}

/// Resolves a Linux path relative to `project_root` and translates it to a Wine drive path.
///
/// If the resolved path falls inside a configured `[mounts]` directory, the longest matching
/// mount drive letter is used (e.g. `W:\src\App.csproj`); otherwise Wine's `Z:\` mapping is used.
pub fn to_wine_path(input: &str, project_root: &Path, mounts: &BTreeMap<char, PathBuf>) -> String {
    let expanded = expand_tilde(input);
    let joined = if expanded.is_absolute() {
        expanded
    } else {
        project_root.join(expanded)
    };
    let abs = normalize_lexical(&joined);

    // Choose the deepest matching mount path (deterministic tie-break by drive letter)
    let mut best_mount: Option<(char, PathBuf, usize)> = None;
    for (&drive, host_root) in mounts {
        let norm_root = normalize_lexical(host_root);
        if let Ok(rel) = abs.strip_prefix(&norm_root) {
            let depth = norm_root.components().count();
            let replace = match &best_mount {
                None => true,
                Some((best_drive, _, best_depth)) => {
                    depth > *best_depth || (depth == *best_depth && drive < *best_drive)
                }
            };
            if replace {
                best_mount = Some((drive, rel.to_path_buf(), depth));
            }
        }
    }

    if let Some((drive, rel, _)) = best_mount {
        let drive_upper = drive.to_ascii_uppercase();
        let rel_str = rel.to_string_lossy().replace('/', "\\");
        if rel_str.is_empty() {
            format!("{drive_upper}:\\")
        } else {
            format!("{drive_upper}:\\{rel_str}")
        }
    } else {
        let linux_str = abs.to_string_lossy().replace('/', "\\");
        if linux_str.starts_with('\\') {
            format!("Z:{linux_str}")
        } else {
            format!("Z:\\{linux_str}")
        }
    }
}

/// Template renderer wrapping MiniJinja with `winpath(...)` and resolved manifest context.
pub struct TemplateEngine {
    env: Environment<'static>,
    context: BTreeMap<String, Value>,
}

impl TemplateEngine {
    /// Builds a template engine seeded with `config` metadata, `[vars]`, and optional `prefix_drive_c`.
    pub fn from_config(config: &ResolvedConfig, prefix_drive_c: Option<&Path>) -> Self {
        let mut env = Environment::new();
        env.set_undefined_behavior(UndefinedBehavior::SemiStrict);

        let root = config.project_root.clone();
        let mounts = config.mounts.clone();
        env.add_function("winpath", move |path: String| -> String {
            to_wine_path(&path, &root, &mounts)
        });

        let mut context = BTreeMap::new();
        for (k, v) in &config.vars {
            context.insert(k.clone(), Value::from_serialize(v));
        }

        // Standard read-only built-in template variables
        context.insert(
            "project_name".to_string(),
            Value::from(config.project_name.clone()),
        );
        context.insert(
            "project_root".to_string(),
            Value::from(config.project_root.display().to_string()),
        );
        context.insert(
            "windows_version".to_string(),
            Value::from(config.windows.version.as_str()),
        );
        context.insert(
            "windows_arch".to_string(),
            Value::from(config.windows.arch.as_str()),
        );
        if let Some(target) = &config.target {
            context.insert("target".to_string(), Value::from(target.clone()));
        }
        if let Some(drive_c) = prefix_drive_c {
            context.insert(
                "prefix_drive_c".to_string(),
                Value::from(drive_c.display().to_string()),
            );
        }

        Self { env, context }
    }

    /// Renders a MiniJinja template string against the loaded variables and functions.
    pub fn render(&self, context_label: &str, template: &str) -> Result<String> {
        let compiled =
            self.env
                .template_from_str(template)
                .map_err(|err| WinesmithError::TemplateRender {
                    context: context_label.to_string(),
                    reason: err.to_string(),
                    help: Some("Check MiniJinja syntax (`{{ var }}`, `{% if ... %}`).".to_string()),
                })?;

        compiled
            .render(&self.context)
            .map_err(|err| WinesmithError::TemplateRender {
                context: context_label.to_string(),
                reason: err.to_string(),
                help: Some(
                    "Ensure referenced variables exist in `[vars]` or are passed via `--var KEY=VALUE`."
                        .to_string(),
                ),
            })
    }
}
