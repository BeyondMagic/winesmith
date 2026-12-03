use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::config::lockfile::validate_sha256_format;
use crate::error::{Result, WinesmithError};

/// Default pinned Kron4ek Wine-Builds release tag (ADR-006 / ADR-007).
pub const DEFAULT_KRON4EK_VERSION: &str = "10.0-staging-amd64-wow64";

/// Default persistence timeout for `wineserver -p` in seconds.
pub const DEFAULT_WINESERVER_PERSIST_SECS: u32 = 30;

/// Supported Windows emulation target versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum WindowsVersion {
    Win7,
    Win10,
    Win11,
}

impl WindowsVersion {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Win7 => "win7",
            Self::Win10 => "win10",
            Self::Win11 => "win11",
        }
    }
}

impl fmt::Display for WindowsVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WindowsVersion {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "win7" => Ok(Self::Win7),
            "win10" => Ok(Self::Win10),
            "win11" => Ok(Self::Win11),
            other => Err(format!(
                "unsupported Windows version `{other}` (expected `win7`, `win10`, or `win11`)"
            )),
        }
    }
}

/// Supported Wine prefix architectures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum WindowsArch {
    Win64,
    Win32,
}

impl WindowsArch {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Win64 => "win64",
            Self::Win32 => "win32",
        }
    }
}

impl fmt::Display for WindowsArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WindowsArch {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "win64" | "x64" | "amd64" => Ok(Self::Win64),
            "win32" | "x86" => Ok(Self::Win32),
            other => Err(format!(
                "unsupported Windows architecture `{other}` (expected `win64` or `win32`)"
            )),
        }
    }
}

/// Display handling strategy for Wine invocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum DisplayMode {
    None,
    Xvfb,
    Host,
}

impl DisplayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Xvfb => "xvfb",
            Self::Host => "host",
        }
    }
}

impl fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DisplayMode {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "headless" => Ok(Self::None),
            "xvfb" => Ok(Self::Xvfb),
            "host" | "gui" => Ok(Self::Host),
            other => Err(format!(
                "unsupported display mode `{other}` (expected `none`, `xvfb`, or `host`)"
            )),
        }
    }
}

/// Runner backend implementation kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum RunnerKind {
    Kron4ek,
    System,
    Proton,
    GeProton,
}

impl RunnerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kron4ek => "kron4ek",
            Self::System => "system",
            Self::Proton => "proton",
            Self::GeProton => "ge-proton",
        }
    }
}

impl fmt::Display for RunnerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Prefix sharing strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrefixMode {
    Shared,
    Isolated,
}

impl PrefixMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Isolated => "isolated",
        }
    }
}

impl fmt::Display for PrefixMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Raw `[project]` section in `winesmith.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectSection {
    pub name: Option<String>,
}

/// Raw `[windows]` section in `winesmith.toml` or target overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowsSection {
    pub version: Option<WindowsVersion>,
    pub arch: Option<WindowsArch>,
    pub display: Option<DisplayMode>,
    pub wineserver_persist_secs: Option<u32>,
}

/// Raw `[runner]` section in `winesmith.toml`, user config, or target overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerSection {
    pub kind: Option<RunnerKind>,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
}

impl RunnerSection {
    /// Parses a concise runner spec such as `system`, `kron4ek:10.0-staging-amd64-wow64`,
    /// `proton`, `proton:Proton 9.0`, `proton:/path/to/proton`, `wine:/path/to/wine`,
    /// or `ge-proton:GE-Proton9-20`.
    pub fn parse_spec(spec: &str) -> Result<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err(WinesmithError::InvalidCliArg {
                arg: "--runner".to_string(),
                reason: "runner specification cannot be empty".to_string(),
                help: Some(
                    "Use `kron4ek[:<tag>]`, `system`, `proton[:<name|/path>]`, `wine:/path`, or `ge-proton:<tag>`."
                        .to_string(),
                ),
            });
        }

        let (head, tail) = match trimmed.split_once(':') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), Some(v.trim())),
            None => (trimmed.to_ascii_lowercase(), None),
        };

        match head.as_str() {
            "kron4ek" => Ok(Self {
                kind: Some(RunnerKind::Kron4ek),
                version: tail.filter(|v| !v.is_empty()).map(ToOwned::to_owned),
                path: None,
            }),
            "system" => {
                if let Some(p) = tail.filter(|v| !v.is_empty()) {
                    Ok(Self {
                        kind: Some(RunnerKind::System),
                        version: None,
                        path: Some(PathBuf::from(p)),
                    })
                } else {
                    Ok(Self {
                        kind: Some(RunnerKind::System),
                        version: None,
                        path: None,
                    })
                }
            }
            "wine" => {
                let Some(p) = tail.filter(|v| !v.is_empty()) else {
                    return Err(WinesmithError::InvalidCliArg {
                        arg: "--runner".to_string(),
                        reason: "`wine:` spec requires a path to a Wine binary or directory"
                            .to_string(),
                        help: Some("Example: `--runner wine:/opt/wine/bin/wine`".to_string()),
                    });
                };
                Ok(Self {
                    kind: Some(RunnerKind::System),
                    version: None,
                    path: Some(PathBuf::from(p)),
                })
            }
            "proton" => match tail.filter(|v| !v.is_empty()) {
                Some(v) if v.starts_with('/') || v.starts_with('~') => Ok(Self {
                    kind: Some(RunnerKind::Proton),
                    version: None,
                    path: Some(PathBuf::from(v)),
                }),
                Some(v) => Ok(Self {
                    kind: Some(RunnerKind::Proton),
                    version: Some(v.to_string()),
                    path: None,
                }),
                None => Ok(Self {
                    kind: Some(RunnerKind::Proton),
                    version: None,
                    path: None,
                }),
            },
            "ge-proton" => Ok(Self {
                kind: Some(RunnerKind::GeProton),
                version: tail.filter(|v| !v.is_empty()).map(ToOwned::to_owned),
                path: None,
            }),
            other => Err(WinesmithError::InvalidCliArg {
                arg: "--runner".to_string(),
                reason: format!("unknown runner kind `{other}`"),
                help: Some(
                    "Supported kinds: `kron4ek`, `system`, `wine:/path`, `proton`, `ge-proton`."
                        .to_string(),
                ),
            }),
        }
    }
}

/// Raw `[prefix]` section in `winesmith.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrefixSection {
    pub mode: Option<PrefixMode>,
    pub name: Option<String>,
    pub dir: Option<PathBuf>,
}

/// A single step inside a hybrid task or `post_install` hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskStep {
    Wine { wine: String },
    Host { host: String },
}

/// Built-in `.NET SDK` toolchain recipe declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DotnetToolchain {
    pub version: String,
    #[serde(default = "default_true")]
    pub shared_nuget_cache: bool,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub templates: Vec<String>,
    pub sha256: Option<String>,
    #[serde(default)]
    pub post_install: Vec<TaskStep>,
}

/// Built-in `Python for Windows` toolchain recipe declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PythonToolchain {
    pub version: String,
    #[serde(default = "default_true")]
    pub shared_pip_cache: bool,
    #[serde(default)]
    pub packages: Vec<String>,
    pub sha256: Option<String>,
    #[serde(default)]
    pub post_install: Vec<TaskStep>,
}

/// Built-in `Inno Setup` packager recipe declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InnoToolchain {
    pub version: String,
    pub sha256: Option<String>,
    #[serde(default)]
    pub post_install: Vec<TaskStep>,
}

/// Built-in `NSIS` packager recipe declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NsisToolchain {
    pub version: String,
    pub sha256: Option<String>,
    #[serde(default)]
    pub post_install: Vec<TaskStep>,
}

/// Declarative Windows registry entry applied during prefix or custom recipe setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegistryEntry {
    pub key: String,
    pub value: String,
    #[serde(default = "default_reg_sz")]
    pub kind: String,
    pub data: String,
}

fn default_reg_sz() -> String {
    "REG_SZ".to_string()
}

fn default_true() -> bool {
    true
}

/// Generic custom toolchain recipe primitive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomToolchain {
    pub url: String,
    pub sha256: Option<String>,
    pub extract_to: Option<String>,
    #[serde(default)]
    pub installer_args: Vec<String>,
    #[serde(default)]
    pub path: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub dll_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub registry: Vec<RegistryEntry>,
    #[serde(default)]
    pub winetricks: Vec<String>,
    #[serde(default)]
    pub post_install: Vec<TaskStep>,
}

/// `[toolchains]` section aggregating built-in and custom recipes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolchainsSection {
    pub dotnet: Option<DotnetToolchain>,
    pub python: Option<PythonToolchain>,
    pub inno: Option<InnoToolchain>,
    pub nsis: Option<NsisToolchain>,
    #[serde(default)]
    pub winetricks: Vec<String>,
    #[serde(default)]
    pub custom: BTreeMap<String, CustomToolchain>,
}

impl ToolchainsSection {
    /// Overlays another `ToolchainsSection` on top of `self`.
    pub fn merge_from(&mut self, other: &Self) {
        if other.dotnet.is_some() {
            self.dotnet.clone_from(&other.dotnet);
        }
        if other.python.is_some() {
            self.python.clone_from(&other.python);
        }
        if other.inno.is_some() {
            self.inno.clone_from(&other.inno);
        }
        if other.nsis.is_some() {
            self.nsis.clone_from(&other.nsis);
        }
        for verb in &other.winetricks {
            if !self.winetricks.contains(verb) {
                self.winetricks.push(verb.clone());
            }
        }
        for (name, spec) in &other.custom {
            self.custom.insert(name.clone(), spec.clone());
        }
    }
}

/// Named `[targets.<name>]` override table.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetOverride {
    pub windows: Option<WindowsSection>,
    pub runner: Option<RunnerSection>,
    pub prefix: Option<PrefixSection>,
    #[serde(default)]
    pub mounts: BTreeMap<String, String>,
    #[serde(default)]
    pub symlinks: BTreeMap<String, String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub vars: BTreeMap<String, toml::Value>,
    pub toolchains: Option<ToolchainsSection>,
}

/// Declarative `[tasks.<name>]` entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSpec {
    pub description: Option<String>,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub forbid_running: Vec<String>,
    pub run: Option<String>,
    pub host: Option<String>,
    #[serde(default)]
    pub steps: Vec<TaskStep>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub cwd: Option<String>,
    pub display: Option<DisplayMode>,
}

impl TaskSpec {
    /// Returns the ordered steps for this task (normalizing `run`, `host`, or `steps`).
    pub fn normalized_steps(&self) -> Vec<TaskStep> {
        if !self.steps.is_empty() {
            return self.steps.clone();
        }
        if let Some(wine) = &self.run {
            return vec![TaskStep::Wine { wine: wine.clone() }];
        }
        if let Some(host) = &self.host {
            return vec![TaskStep::Host { host: host.clone() }];
        }
        Vec::new()
    }
}

/// Raw `winesmith.toml` or `winesmith.local.toml` manifest document.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawManifest {
    pub project: Option<ProjectSection>,
    pub windows: Option<WindowsSection>,
    pub runner: Option<RunnerSection>,
    pub prefix: Option<PrefixSection>,
    #[serde(default)]
    pub mounts: BTreeMap<String, String>,
    #[serde(default)]
    pub symlinks: BTreeMap<String, String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub vars: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub toolchains: ToolchainsSection,
    #[serde(default)]
    pub targets: BTreeMap<String, TargetOverride>,
    #[serde(default)]
    pub tasks: BTreeMap<String, TaskSpec>,
}

/// User-global configuration file (`~/.config/winesmith/config.toml`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserConfig {
    pub windows: Option<WindowsSection>,
    pub runner: Option<RunnerSection>,
    pub prefix: Option<PrefixSection>,
    pub steam_root: Option<PathBuf>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub vars: BTreeMap<String, toml::Value>,
}

/// Fully merged, validated Windows settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedWindows {
    pub version: WindowsVersion,
    pub arch: WindowsArch,
    pub display: DisplayMode,
    pub wineserver_persist_secs: u32,
}

/// Fully merged, validated runner settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedRunner {
    pub kind: RunnerKind,
    pub version: Option<String>,
    pub path: Option<PathBuf>,
}

/// Fully merged, validated prefix settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedPrefix {
    pub mode: PrefixMode,
    pub name: Option<String>,
    pub dir: Option<PathBuf>,
}

/// Effective configuration produced after merging all six layers and selecting a target.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedConfig {
    pub project_name: String,
    pub project_root: PathBuf,
    pub manifest_path: PathBuf,
    pub local_manifest_path: Option<PathBuf>,
    pub lockfile_path: PathBuf,
    pub target: Option<String>,
    pub steam_root: Option<PathBuf>,
    pub windows: ResolvedWindows,
    pub runner: ResolvedRunner,
    pub prefix: ResolvedPrefix,
    pub mounts: BTreeMap<char, PathBuf>,
    pub symlinks: BTreeMap<String, String>,
    pub env: BTreeMap<String, String>,
    pub vars: BTreeMap<String, serde_json::Value>,
    pub toolchains: ToolchainsSection,
    pub available_targets: Vec<String>,
    pub tasks: BTreeMap<String, TaskSpec>,
}

/// Converts a `toml::Value` into an equivalent `serde_json::Value` for template rendering and `--json`.
pub fn toml_to_json(value: toml::Value) -> serde_json::Value {
    match value {
        toml::Value::String(s) => serde_json::Value::String(s),
        toml::Value::Integer(i) => serde_json::Value::from(i),
        toml::Value::Float(f) => serde_json::Number::from_f64(f)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        toml::Value::Boolean(b) => serde_json::Value::Bool(b),
        toml::Value::Datetime(dt) => serde_json::Value::String(dt.to_string()),
        toml::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(toml_to_json).collect())
        }
        toml::Value::Table(map) => {
            let obj = map.into_iter().map(|(k, v)| (k, toml_to_json(v))).collect();
            serde_json::Value::Object(obj)
        }
    }
}

/// Parses a `KEY=VALUE` CLI override string, inferring boolean and integer scalars when unambiguous.
pub fn parse_var_override(raw: &str) -> Result<(String, serde_json::Value)> {
    let Some((key, val)) = raw.split_once('=') else {
        return Err(WinesmithError::InvalidCliArg {
            arg: raw.to_string(),
            reason: "expected `KEY=VALUE` format".to_string(),
            help: Some("Example: `config=Release` or `--var profile=true`".to_string()),
        });
    };

    let key = key.trim();
    if key.is_empty() {
        return Err(WinesmithError::InvalidCliArg {
            arg: raw.to_string(),
            reason: "variable key cannot be empty".to_string(),
            help: None,
        });
    }

    let parsed = match val {
        "true" => serde_json::Value::Bool(true),
        "false" => serde_json::Value::Bool(false),
        other => other.parse::<i64>().map_or_else(
            |_| serde_json::Value::String(other.to_string()),
            serde_json::Value::from,
        ),
    };

    Ok((key.to_string(), parsed))
}

/// Validates semantic invariants on a parsed manifest and emits `miette` diagnostics on failure.
pub fn validate_manifest(
    path: &Path,
    raw_source: Option<&str>,
    manifest: &RawManifest,
) -> Result<()> {
    validate_mounts(path, raw_source, &manifest.mounts)?;
    validate_symlinks(path, raw_source, &manifest.symlinks)?;
    validate_toolchains(path, raw_source, &manifest.toolchains)?;

    for (target_name, target) in &manifest.targets {
        if target_name.trim().is_empty() {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some("[targets"),
                "target name cannot be empty",
                "empty target name",
                None,
            ));
        }
        validate_mounts(path, raw_source, &target.mounts)?;
        validate_symlinks(path, raw_source, &target.symlinks)?;
        if let Some(tc) = &target.toolchains {
            validate_toolchains(path, raw_source, tc)?;
        }
    }

    validate_tasks(path, raw_source, &manifest.tasks, true)?;
    Ok(())
}

/// Validates task definitions and dependency graphs (used both per-file and after merging local overrides).
pub fn validate_merged_tasks(
    path: &Path,
    raw_source: Option<&str>,
    tasks: &BTreeMap<String, TaskSpec>,
) -> Result<()> {
    validate_tasks(path, raw_source, tasks, true)
}

/// Validates a partial override manifest (`winesmith.local.toml`), deferring cross-file task
/// dependency checks until after merging with `winesmith.toml`.
pub fn validate_local_manifest(
    path: &Path,
    raw_source: Option<&str>,
    manifest: &RawManifest,
) -> Result<()> {
    validate_mounts(path, raw_source, &manifest.mounts)?;
    validate_symlinks(path, raw_source, &manifest.symlinks)?;
    validate_toolchains(path, raw_source, &manifest.toolchains)?;

    for (target_name, target) in &manifest.targets {
        if target_name.trim().is_empty() {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some("[targets"),
                "target name cannot be empty",
                "empty target name",
                None,
            ));
        }
        validate_mounts(path, raw_source, &target.mounts)?;
        validate_symlinks(path, raw_source, &target.symlinks)?;
        if let Some(tc) = &target.toolchains {
            validate_toolchains(path, raw_source, tc)?;
        }
    }

    validate_tasks(path, raw_source, &manifest.tasks, false)?;
    Ok(())
}

fn validate_mounts(
    path: &Path,
    raw_source: Option<&str>,
    mounts: &BTreeMap<String, String>,
) -> Result<()> {
    for (drive, target) in mounts {
        let lower = drive.trim().to_ascii_lowercase();
        let mut chars = lower.chars();
        let first = chars.next();
        let is_single_letter =
            first.is_some_and(|c| c.is_ascii_lowercase()) && chars.next().is_none();

        if !is_single_letter || matches!(first, Some('c' | 'z')) {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(drive.as_str()),
                format!("invalid mount drive `{drive}`"),
                "must be a single drive letter `a` through `y` excluding reserved `c` and `z`",
                Some("Use a drive letter such as `w = \".\"` under `[mounts]`.".to_string()),
            ));
        }

        if target.trim().is_empty() {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(drive.as_str()),
                format!("mount drive `{drive}` has an empty host path"),
                "empty mount path",
                Some("Provide a relative or absolute host path, e.g. `w = \".\"`.".to_string()),
            ));
        }
    }
    Ok(())
}

fn validate_symlinks(
    path: &Path,
    raw_source: Option<&str>,
    symlinks: &BTreeMap<String, String>,
) -> Result<()> {
    for dest in symlinks.keys() {
        let trimmed = dest.trim();
        let has_parent_traversal = trimmed.split(['/', '\\']).any(|seg| seg == "..");
        if trimmed.is_empty()
            || trimmed.starts_with('/')
            || trimmed.starts_with('\\')
            || has_parent_traversal
        {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(dest.as_str()),
                format!("invalid symlink destination `{dest}` inside `drive_c`"),
                "must be a relative path inside drive_c without `..` segments",
                Some(
                    "Example: `\"users/steamuser/AppData/Local/App\" = \"/host/path\"`."
                        .to_string(),
                ),
            ));
        }
    }
    Ok(())
}

fn validate_toolchains(
    path: &Path,
    raw_source: Option<&str>,
    tc: &ToolchainsSection,
) -> Result<()> {
    if let Some(d) = &tc.dotnet
        && let Some(sha) = &d.sha256
    {
        validate_sha256_format("toolchains.dotnet", sha)?;
    }
    if let Some(p) = &tc.python
        && let Some(sha) = &p.sha256
    {
        validate_sha256_format("toolchains.python", sha)?;
    }
    if let Some(i) = &tc.inno
        && let Some(sha) = &i.sha256
    {
        validate_sha256_format("toolchains.inno", sha)?;
    }
    if let Some(n) = &tc.nsis
        && let Some(sha) = &n.sha256
    {
        validate_sha256_format("toolchains.nsis", sha)?;
    }

    for (name, custom) in &tc.custom {
        if !(custom.url.starts_with("https://")
            || custom.url.starts_with("http://")
            || custom.url.starts_with("file://"))
        {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(custom.url.as_str()),
                format!(
                    "custom toolchain `{name}` has unsupported URL `{}`",
                    custom.url
                ),
                "expected `https://`, `http://`, or `file://` URL",
                None,
            ));
        }

        if let Some(sha) = &custom.sha256 {
            validate_sha256_format(&format!("toolchains.custom.{name}"), sha)?;
        }

        if custom.extract_to.is_none() && custom.installer_args.is_empty() {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(name.as_str()),
                format!(
                    "custom toolchain `{name}` must declare `extract_to` or non-empty `installer_args`"
                ),
                "missing provisioning mode (`extract_to` or `installer_args`)",
                Some(
                    "Set `extract_to = \"C:\\\\tools\\\\sdk\"` for archives or `installer_args = [\"/VERYSILENT\"]` for installers."
                        .to_string(),
                ),
            ));
        }
    }

    Ok(())
}

fn validate_tasks(
    path: &Path,
    raw_source: Option<&str>,
    tasks: &BTreeMap<String, TaskSpec>,
    check_depends: bool,
) -> Result<()> {
    for (name, task) in tasks {
        let mode_count = usize::from(task.run.is_some())
            + usize::from(task.host.is_some())
            + usize::from(!task.steps.is_empty());

        if mode_count == 0 && task.depends.is_empty() {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(name.as_str()),
                format!("task `{name}` defines no executable command or dependencies"),
                "specify `run`, `host`, `steps`, or `depends`",
                Some(
                    "Add `run = \"...\"`, `host = \"...\"`, `steps = [...]`, or `depends = [...]`."
                        .to_string(),
                ),
            ));
        }

        if mode_count > 1 {
            return Err(WinesmithError::validation(
                path.to_path_buf(),
                raw_source,
                Some(name.as_str()),
                format!("task `{name}` mixes `run`, `host`, and/or `steps`"),
                "only one execution form may be set per task",
                Some(
                    "Use `steps = [{ wine = \"...\" }, { host = \"...\" }]` for multi-step tasks."
                        .to_string(),
                ),
            ));
        }

        for pattern in &task.forbid_running {
            if let Err(err) = regex::Regex::new(pattern) {
                return Err(WinesmithError::validation(
                    path.to_path_buf(),
                    raw_source,
                    Some(pattern.as_str()),
                    format!("task `{name}` has invalid `forbid_running` regex `{pattern}`: {err}"),
                    "invalid regular expression",
                    Some(
                        "Provide a valid Rust regex pattern, e.g. `(?i)Dungeons.*\\.exe`."
                            .to_string(),
                    ),
                ));
            }
        }

        if check_depends {
            for dep in &task.depends {
                if !tasks.contains_key(dep) {
                    return Err(WinesmithError::validation(
                        path.to_path_buf(),
                        raw_source,
                        Some(dep.as_str()),
                        format!("task `{name}` depends on unknown task `{dep}`"),
                        "unknown dependency task",
                        None,
                    ));
                }
            }
        }
    }

    if check_depends {
        // Detect dependency cycles via DFS three-color marking
        let mut visiting = BTreeSet::new();
        let mut visited = BTreeSet::new();
        for task_name in tasks.keys() {
            detect_task_cycle(
                path,
                raw_source,
                tasks,
                task_name,
                &mut visiting,
                &mut visited,
            )?;
        }
    }

    Ok(())
}

fn detect_task_cycle<'a>(
    path: &Path,
    raw_source: Option<&str>,
    tasks: &'a BTreeMap<String, TaskSpec>,
    current: &'a str,
    visiting: &mut BTreeSet<&'a str>,
    visited: &mut BTreeSet<&'a str>,
) -> Result<()> {
    if visited.contains(current) {
        return Ok(());
    }
    if !visiting.insert(current) {
        return Err(WinesmithError::validation(
            path.to_path_buf(),
            raw_source,
            Some(current),
            format!("cyclic task dependency involving `{current}`"),
            "dependency cycle detected here",
            Some("Break the cycle in `[tasks.<name>].depends`.".to_string()),
        ));
    }

    if let Some(spec) = tasks.get(current) {
        for dep in &spec.depends {
            detect_task_cycle(path, raw_source, tasks, dep, visiting, visited)?;
        }
    }

    visiting.remove(current);
    visited.insert(current);
    Ok(())
}
