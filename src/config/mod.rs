pub mod lockfile;
pub mod schema;
pub mod template;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use directories::ProjectDirs;

use crate::cli::TargetOverrideFlags;
use crate::config::schema::{
    DEFAULT_KRON4EK_VERSION, DEFAULT_WINESERVER_PERSIST_SECS, DisplayMode, PrefixMode,
    PrefixSection, RawManifest, ResolvedConfig, ResolvedPrefix, ResolvedRunner, ResolvedWindows,
    RunnerKind, RunnerSection, TargetOverride, TaskSpec, ToolchainsSection, UserConfig,
    WindowsArch, WindowsSection, WindowsVersion, parse_var_override, toml_to_json,
    validate_local_manifest, validate_manifest, validate_merged_tasks,
};
use crate::config::template::{expand_tilde, normalize_lexical};
use crate::error::{Result, WinesmithError};

/// Standard project manifest filename.
pub const MANIFEST_FILENAME: &str = "winesmith.toml";

/// Standard gitignored local override filename.
pub const LOCAL_MANIFEST_FILENAME: &str = "winesmith.local.toml";

/// Standard committed lockfile filename.
pub const LOCKFILE_FILENAME: &str = "winesmith.lock";

/// CLI-level overrides layered last (highest precedence).
#[derive(Debug, Clone, Default)]
pub struct CliOverrides {
    pub target: Option<String>,
    pub runner: Option<String>,
    pub win: Option<WindowsVersion>,
    pub arch: Option<WindowsArch>,
    pub display: Option<DisplayMode>,
    pub gui: bool,
    pub vars: Vec<String>,
}

impl From<&TargetOverrideFlags> for CliOverrides {
    fn from(flags: &TargetOverrideFlags) -> Self {
        Self {
            target: flags.target.clone(),
            runner: flags.runner.clone(),
            win: flags.win,
            arch: flags.arch,
            display: flags.display,
            gui: flags.gui,
            vars: flags.vars.clone(),
        }
    }
}

/// Explicit inputs for deterministic layered configuration resolution.
#[derive(Debug, Clone)]
pub struct LoadOptions {
    pub cwd: PathBuf,
    pub manifest_path: Option<PathBuf>,
    pub user_config_path: Option<PathBuf>,
    pub env_vars: BTreeMap<String, String>,
    pub cli: CliOverrides,
}

impl LoadOptions {
    /// Constructs load options using the live host working directory, XDG config path, and process env.
    pub fn from_process(manifest_path: Option<PathBuf>, cli: CliOverrides) -> Result<Self> {
        let cwd = std::env::current_dir().map_err(|source| WinesmithError::Io {
            action: "reading current working directory".to_string(),
            path: PathBuf::from("."),
            source,
        })?;
        let env_vars = std::env::vars().collect();
        Ok(Self {
            cwd,
            manifest_path,
            user_config_path: default_user_config_path(),
            env_vars,
            cli,
        })
    }
}

/// Returns the XDG user config file path (`$XDG_CONFIG_HOME/winesmith/config.toml`).
pub fn default_user_config_path() -> Option<PathBuf> {
    ProjectDirs::from("", "", "winesmith").map(|dirs| dirs.config_dir().join("config.toml"))
}

/// Searches upward from `start_dir` for a `winesmith.toml` file.
pub fn discover_manifest(start_dir: &Path) -> Option<PathBuf> {
    let mut cursor = normalize_lexical(start_dir);
    loop {
        let candidate = cursor.join(MANIFEST_FILENAME);
        if candidate.is_file() {
            return Some(candidate);
        }
        if !cursor.pop() {
            return None;
        }
    }
}

/// Mutable accumulator merged across layers 1 through 6 before freezing into `ResolvedConfig`.
struct MergeState {
    project_name: String,
    steam_root: Option<PathBuf>,
    windows: ResolvedWindows,
    runner: ResolvedRunner,
    prefix: ResolvedPrefix,
    raw_mounts: BTreeMap<String, String>,
    symlinks: BTreeMap<String, String>,
    env: BTreeMap<String, String>,
    vars: BTreeMap<String, serde_json::Value>,
    toolchains: ToolchainsSection,
    targets: BTreeMap<String, TargetOverride>,
    tasks: BTreeMap<String, TaskSpec>,
}

impl MergeState {
    fn from_defaults(project_root: &Path) -> Self {
        let project_name = project_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("winesmith-project")
            .to_string();

        Self {
            project_name,
            steam_root: None,
            windows: ResolvedWindows {
                version: WindowsVersion::Win10,
                arch: WindowsArch::Win64,
                display: DisplayMode::None,
                wineserver_persist_secs: DEFAULT_WINESERVER_PERSIST_SECS,
            },
            runner: ResolvedRunner {
                kind: RunnerKind::Kron4ek,
                version: Some(DEFAULT_KRON4EK_VERSION.to_string()),
                path: None,
            },
            prefix: ResolvedPrefix {
                mode: PrefixMode::Shared,
                name: None,
                dir: None,
            },
            raw_mounts: BTreeMap::new(),
            symlinks: BTreeMap::new(),
            env: BTreeMap::new(),
            vars: BTreeMap::new(),
            toolchains: ToolchainsSection::default(),
            targets: BTreeMap::new(),
            tasks: BTreeMap::new(),
        }
    }

    fn apply_user_config(&mut self, uc: &UserConfig) {
        apply_windows(&mut self.windows, uc.windows.as_ref());
        apply_runner(&mut self.runner, uc.runner.as_ref());
        apply_prefix(&mut self.prefix, uc.prefix.as_ref());
        if let Some(sr) = &uc.steam_root {
            self.steam_root = Some(expand_tilde(&sr.to_string_lossy()));
        }
        self.env.extend(uc.env.clone());
        for (k, v) in &uc.vars {
            self.vars.insert(k.clone(), toml_to_json(v.clone()));
        }
    }

    fn apply_manifest(&mut self, manifest: &RawManifest) {
        if let Some(proj) = &manifest.project
            && let Some(name) = &proj.name
        {
            self.project_name.clone_from(name);
        }
        apply_windows(&mut self.windows, manifest.windows.as_ref());
        apply_runner(&mut self.runner, manifest.runner.as_ref());
        apply_prefix(&mut self.prefix, manifest.prefix.as_ref());
        self.raw_mounts.extend(manifest.mounts.clone());
        self.symlinks.extend(manifest.symlinks.clone());
        self.env.extend(manifest.env.clone());
        for (k, v) in &manifest.vars {
            self.vars.insert(k.clone(), toml_to_json(v.clone()));
        }
        self.toolchains.merge_from(&manifest.toolchains);
        for (name, target) in &manifest.targets {
            self.targets.insert(name.clone(), target.clone());
        }
        for (name, task) in &manifest.tasks {
            self.tasks.insert(name.clone(), task.clone());
        }
    }

    fn apply_target(&mut self, target_name: &str) -> Result<()> {
        let Some(target) = self.targets.get(target_name).cloned() else {
            let available: Vec<String> = self.targets.keys().cloned().collect();
            let hint = if available.is_empty() {
                "No `[targets.<name>]` sections are declared in winesmith.toml.".to_string()
            } else {
                format!("Available targets: {}", available.join(", "))
            };
            return Err(WinesmithError::UnknownTarget {
                target: target_name.to_string(),
                help: hint,
            });
        };

        apply_windows(&mut self.windows, target.windows.as_ref());
        apply_runner(&mut self.runner, target.runner.as_ref());
        apply_prefix(&mut self.prefix, target.prefix.as_ref());
        self.raw_mounts.extend(target.mounts);
        self.symlinks.extend(target.symlinks);
        self.env.extend(target.env);
        for (k, v) in target.vars {
            self.vars.insert(k, toml_to_json(v));
        }
        if let Some(tc) = &target.toolchains {
            self.toolchains.merge_from(tc);
        }
        Ok(())
    }

    fn apply_cli(&mut self, cli: &CliOverrides) -> Result<()> {
        if let Some(spec) = &cli.runner {
            let parsed = RunnerSection::parse_spec(spec)?;
            apply_runner(&mut self.runner, Some(&parsed));
        }
        if let Some(win) = cli.win {
            self.windows.version = win;
        }
        if let Some(arch) = cli.arch {
            self.windows.arch = arch;
        }
        if cli.gui {
            self.windows.display = DisplayMode::Host;
        } else if let Some(display) = cli.display {
            self.windows.display = display;
        }
        for raw_var in &cli.vars {
            let (k, v) = parse_var_override(raw_var)?;
            self.vars.insert(k, v);
        }
        Ok(())
    }
}

/// Loads and resolves effective project configuration across all six precedence layers.
pub fn load(options: &LoadOptions) -> Result<ResolvedConfig> {
    let manifest_path = resolve_manifest_path(options)?;
    let project_root = manifest_path
        .parent()
        .map_or_else(|| options.cwd.clone(), Path::to_path_buf);

    let mut state = MergeState::from_defaults(&project_root);

    // Layer 2: optional user global config (~/.config/winesmith/config.toml)
    if let Some(user_path) = &options.user_config_path
        && user_path.is_file()
    {
        let user_config = parse_toml_file::<UserConfig>(user_path)?;
        state.apply_user_config(&user_config);
    }

    // Layer 3: project manifest (winesmith.toml)
    let project_manifest = load_validated_manifest(&manifest_path, "reading project manifest")?;
    state.apply_manifest(&project_manifest);

    // Layer 4: optional gitignored local override (winesmith.local.toml)
    let local_candidate = project_root.join(LOCAL_MANIFEST_FILENAME);
    let local_manifest_path = if local_candidate.is_file() {
        let local_manifest =
            load_validated_local_manifest(&local_candidate, "reading local manifest override")?;
        state.apply_manifest(&local_manifest);
        validate_merged_tasks(&local_candidate, None, &state.tasks)?;
        Some(local_candidate)
    } else {
        None
    };

    let available_targets: Vec<String> = state.targets.keys().cloned().collect();

    if let Some(target_name) = &options.cli.target {
        state.apply_target(target_name)?;
    }

    // Layer 5: WINESMITH_* environment variables
    apply_env_overrides(&options.env_vars, &mut state)?;

    // Layer 6: CLI overrides
    state.apply_cli(&options.cli)?;

    let mounts = normalize_mounts(&project_root, state.raw_mounts);
    let lockfile_path = project_root.join(LOCKFILE_FILENAME);

    Ok(ResolvedConfig {
        project_name: state.project_name,
        project_root,
        manifest_path,
        local_manifest_path,
        lockfile_path,
        target: options.cli.target.clone(),
        steam_root: state.steam_root,
        windows: state.windows,
        runner: state.runner,
        prefix: state.prefix,
        mounts,
        symlinks: state.symlinks,
        env: state.env,
        vars: state.vars,
        toolchains: state.toolchains,
        available_targets,
        tasks: state.tasks,
    })
}

/// Loads `winesmith.toml` if present, or synthesizes an in-memory ad-hoc `ResolvedConfig`
/// from defaults, user `config.toml`, `WINESMITH_*` env vars, and CLI flags when no manifest exists.
pub fn load_or_adhoc(options: &LoadOptions) -> Result<ResolvedConfig> {
    if options.manifest_path.is_some() || discover_manifest(&options.cwd).is_some() {
        return load(options);
    }

    if let Some(target) = &options.cli.target {
        return Err(WinesmithError::UnknownTarget {
            target: target.clone(),
            help: "No `winesmith.toml` manifest was found; `--target` requires a project manifest."
                .to_string(),
        });
    }

    let project_root = normalize_lexical(&options.cwd);
    let mut state = MergeState::from_defaults(&project_root);

    if let Some(user_path) = &options.user_config_path
        && user_path.is_file()
    {
        let user_config = parse_toml_file::<UserConfig>(user_path)?;
        state.apply_user_config(&user_config);
    }

    apply_env_overrides(&options.env_vars, &mut state)?;
    state.apply_cli(&options.cli)?;

    let mounts = normalize_mounts(&project_root, state.raw_mounts);
    let manifest_path = project_root.join(MANIFEST_FILENAME);
    let lockfile_path = project_root.join(LOCKFILE_FILENAME);

    Ok(ResolvedConfig {
        project_name: state.project_name,
        project_root,
        manifest_path,
        local_manifest_path: None,
        lockfile_path,
        target: None,
        steam_root: state.steam_root,
        windows: state.windows,
        runner: state.runner,
        prefix: state.prefix,
        mounts,
        symlinks: state.symlinks,
        env: state.env,
        vars: state.vars,
        toolchains: state.toolchains,
        available_targets: Vec::new(),
        tasks: BTreeMap::new(),
    })
}

fn resolve_manifest_path(options: &LoadOptions) -> Result<PathBuf> {
    let manifest_path = match &options.manifest_path {
        Some(explicit) => {
            if explicit.is_absolute() {
                normalize_lexical(explicit)
            } else {
                normalize_lexical(&options.cwd.join(explicit))
            }
        }
        None => {
            discover_manifest(&options.cwd).ok_or_else(|| WinesmithError::ManifestNotFound {
                start_dir: options.cwd.clone(),
            })?
        }
    };

    if !manifest_path.is_file() {
        return Err(WinesmithError::ManifestNotFound {
            start_dir: manifest_path,
        });
    }

    Ok(manifest_path)
}

fn load_validated_manifest(path: &Path, action: &str) -> Result<RawManifest> {
    let raw = std::fs::read_to_string(path).map_err(|source| WinesmithError::Io {
        action: action.to_string(),
        path: path.to_path_buf(),
        source,
    })?;
    let parsed: RawManifest = toml::from_str(&raw)
        .map_err(|err| WinesmithError::from_toml_de(path.to_path_buf(), raw.clone(), &err))?;
    validate_manifest(path, Some(&raw), &parsed)?;
    Ok(parsed)
}

fn load_validated_local_manifest(path: &Path, action: &str) -> Result<RawManifest> {
    let raw = std::fs::read_to_string(path).map_err(|source| WinesmithError::Io {
        action: action.to_string(),
        path: path.to_path_buf(),
        source,
    })?;
    let parsed: RawManifest = toml::from_str(&raw)
        .map_err(|err| WinesmithError::from_toml_de(path.to_path_buf(), raw.clone(), &err))?;
    validate_local_manifest(path, Some(&raw), &parsed)?;
    Ok(parsed)
}

fn normalize_mounts(
    project_root: &Path,
    raw_mounts: BTreeMap<String, String>,
) -> BTreeMap<char, PathBuf> {
    let mut mounts = BTreeMap::new();
    for (drive_key, host_str) in raw_mounts {
        if let Some(ch) = drive_key.trim().to_ascii_lowercase().chars().next() {
            let expanded = expand_tilde(&host_str);
            let abs = if expanded.is_absolute() {
                normalize_lexical(&expanded)
            } else {
                normalize_lexical(&project_root.join(expanded))
            };
            mounts.insert(ch, abs);
        }
    }
    mounts
}

fn parse_toml_file<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let raw = std::fs::read_to_string(path).map_err(|source| WinesmithError::Io {
        action: "reading TOML file".to_string(),
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&raw).map_err(|err| WinesmithError::from_toml_de(path.to_path_buf(), raw, &err))
}

fn apply_windows(dst: &mut ResolvedWindows, src: Option<&WindowsSection>) {
    let Some(w) = src else { return };
    if let Some(v) = w.version {
        dst.version = v;
    }
    if let Some(a) = w.arch {
        dst.arch = a;
    }
    if let Some(d) = w.display {
        dst.display = d;
    }
    if let Some(p) = w.wineserver_persist_secs {
        dst.wineserver_persist_secs = p;
    }
}

fn apply_runner(dst: &mut ResolvedRunner, src: Option<&RunnerSection>) {
    let Some(r) = src else { return };
    if let Some(kind) = r.kind {
        let kind_changed = dst.kind != kind;
        dst.kind = kind;
        if kind_changed {
            // Avoid leaking Kron4ek default version string into system/proton runners
            dst.version = match kind {
                RunnerKind::Kron4ek => Some(DEFAULT_KRON4EK_VERSION.to_string()),
                RunnerKind::System | RunnerKind::Proton | RunnerKind::GeProton => None,
            };
            dst.path = None;
        }
    }
    if r.version.is_some() {
        dst.version.clone_from(&r.version);
    }
    if let Some(p) = &r.path {
        dst.path = Some(expand_tilde(&p.to_string_lossy()));
    }
}

fn apply_prefix(dst: &mut ResolvedPrefix, src: Option<&PrefixSection>) {
    let Some(p) = src else { return };
    if let Some(m) = p.mode {
        dst.mode = m;
    }
    if p.name.is_some() {
        dst.name.clone_from(&p.name);
    }
    if let Some(d) = &p.dir {
        dst.dir = Some(expand_tilde(&d.to_string_lossy()));
    }
}

fn apply_env_overrides(env_vars: &BTreeMap<String, String>, state: &mut MergeState) -> Result<()> {
    if let Some(spec) = env_vars.get("WINESMITH_RUNNER").filter(|v| !v.is_empty()) {
        let parsed = RunnerSection::parse_spec(spec)?;
        apply_runner(&mut state.runner, Some(&parsed));
    }
    if let Some(win) = env_vars.get("WINESMITH_WIN").filter(|v| !v.is_empty()) {
        state.windows.version =
            WindowsVersion::from_str(win).map_err(|reason| WinesmithError::InvalidCliArg {
                arg: "WINESMITH_WIN".to_string(),
                reason,
                help: None,
            })?;
    }
    if let Some(arch) = env_vars.get("WINESMITH_ARCH").filter(|v| !v.is_empty()) {
        state.windows.arch =
            WindowsArch::from_str(arch).map_err(|reason| WinesmithError::InvalidCliArg {
                arg: "WINESMITH_ARCH".to_string(),
                reason,
                help: None,
            })?;
    }
    if let Some(display) = env_vars.get("WINESMITH_DISPLAY").filter(|v| !v.is_empty()) {
        state.windows.display =
            DisplayMode::from_str(display).map_err(|reason| WinesmithError::InvalidCliArg {
                arg: "WINESMITH_DISPLAY".to_string(),
                reason,
                help: None,
            })?;
    }
    if let Some(pfx) = env_vars.get("WINESMITH_PREFIX").filter(|v| !v.is_empty()) {
        state.prefix.dir = Some(expand_tilde(pfx));
    }
    if let Some(sr) = env_vars
        .get("WINESMITH_STEAM_ROOT")
        .filter(|v| !v.is_empty())
    {
        state.steam_root = Some(expand_tilde(sr));
    }

    for (k, v) in env_vars {
        if let Some(var_name) = k.strip_prefix("WINESMITH_VAR_")
            && !var_name.is_empty()
        {
            let normalized_key = var_name.to_ascii_lowercase();
            let (_, parsed_val) = parse_var_override(&format!("{normalized_key}={v}"))?;
            state.vars.insert(normalized_key, parsed_val);
        }
    }

    Ok(())
}
