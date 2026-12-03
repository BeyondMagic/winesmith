use std::path::PathBuf;

use miette::{Diagnostic, NamedSource, SourceSpan};
use thiserror::Error;

/// Standard exit codes returned by the `winesmith` CLI.
pub mod exit_codes {
    pub const SUCCESS: u8 = 0;
    pub const RUNTIME: u8 = 1;
    pub const CONFIG_OR_CLI: u8 = 2;
    pub const LOCKFILE_OR_INTEGRITY: u8 = 3;
    pub const GUARD_BLOCKED: u8 = 4;
}

/// Boxed source-span diagnostic for TOML syntax and deserialization failures.
#[derive(Debug, Error, Diagnostic)]
#[error("failed to parse TOML in `{path}`: {reason}")]
#[diagnostic(code(winesmith::config::toml_parse))]
pub struct TomlParseError {
    pub path: PathBuf,
    pub reason: String,
    #[source_code]
    pub src: NamedSource<String>,
    #[label("{reason}")]
    pub span: Option<SourceSpan>,
    #[help]
    pub help: Option<String>,
}

/// Boxed source-span diagnostic for semantic manifest validation failures.
#[derive(Debug, Error, Diagnostic)]
#[error("invalid manifest configuration in `{path}`: {message}")]
#[diagnostic(code(winesmith::config::validation))]
pub struct ManifestValidationError {
    pub path: PathBuf,
    pub message: String,
    #[source_code]
    pub src: Option<NamedSource<String>>,
    #[label("{label}")]
    pub span: Option<SourceSpan>,
    pub label: String,
    #[help]
    pub help: Option<String>,
}

/// Top-level typed error for `winesmith`, enriched with `miette` diagnostics.
#[derive(Debug, Error, Diagnostic)]
pub enum WinesmithError {
    #[error("could not locate a `winesmith.toml` manifest starting from `{start_dir}`")]
    #[diagnostic(
        code(winesmith::config::manifest_not_found),
        help("Run `winesmith init` to create a manifest, or pass `--manifest-path <FILE>`.")
    )]
    ManifestNotFound { start_dir: PathBuf },

    #[error(transparent)]
    #[diagnostic(transparent)]
    TomlParse(#[from] Box<TomlParseError>),

    #[error(transparent)]
    #[diagnostic(transparent)]
    ManifestValidation(#[from] Box<ManifestValidationError>),

    #[error("unknown target `{target}`")]
    #[diagnostic(code(winesmith::config::unknown_target))]
    UnknownTarget {
        target: String,
        #[help]
        help: String,
    },

    #[error("unknown task `{task}`")]
    #[diagnostic(code(winesmith::tasks::unknown_task))]
    UnknownTask {
        task: String,
        #[help]
        help: String,
    },

    #[error("invalid CLI argument `{arg}`: {reason}")]
    #[diagnostic(code(winesmith::cli::invalid_arg))]
    InvalidCliArg {
        arg: String,
        reason: String,
        #[help]
        help: Option<String>,
    },

    #[error("template rendering failed in `{context}`: {reason}")]
    #[diagnostic(code(winesmith::template::render))]
    TemplateRender {
        context: String,
        reason: String,
        #[help]
        help: Option<String>,
    },

    #[error("lockfile `{path}` is required under `--locked` mode but does not exist")]
    #[diagnostic(
        code(winesmith::lockfile::missing),
        help(
            "Run `winesmith setup` without `--locked` to generate `winesmith.lock`, then commit it."
        )
    )]
    LockfileMissing { path: PathBuf },

    #[error("lockfile mismatch for `{subject}`: {reason}")]
    #[diagnostic(
        code(winesmith::lockfile::mismatch),
        help(
            "Re-run `winesmith setup` to update `winesmith.lock`, or verify your manifest matches the committed lockfile."
        )
    )]
    LockfileMismatch { subject: String, reason: String },

    #[error("invalid SHA-256 digest `{digest}` for `{subject}`")]
    #[diagnostic(
        code(winesmith::integrity::invalid_sha256),
        help("Provide a 64-character hexadecimal SHA-256 digest.")
    )]
    InvalidSha256 { subject: String, digest: String },

    #[error("SHA-256 checksum mismatch for `{subject}`: expected {expected}, got {actual}")]
    #[diagnostic(
        code(winesmith::integrity::checksum_mismatch),
        help("The downloaded or cached artifact may be corrupted or modified upstream.")
    )]
    ChecksumMismatch {
        subject: String,
        expected: String,
        actual: String,
    },

    #[error("blocked by `forbid_running` guard: matching process `{process}` is currently active")]
    #[diagnostic(
        code(winesmith::guard::process_running),
        help("Close the conflicting process before re-running this task.")
    )]
    ProcessGuardBlocked { process: String },

    #[error("I/O error while {action} `{path}`: {source}")]
    #[diagnostic(code(winesmith::io))]
    Io {
        action: String,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("HTTP request failed for `{url}`: {reason}")]
    #[diagnostic(
        code(winesmith::network::http),
        help(
            "Check network connectivity, proxy settings, and the configured runner or toolchain version."
        )
    )]
    HttpRequest { url: String, reason: String },

    #[error("failed to extract archive `{path}`: {reason}")]
    #[diagnostic(code(winesmith::archive::extract))]
    ArchiveExtract { path: PathBuf, reason: String },

    #[error("runner `{spec}` could not be located")]
    #[diagnostic(code(winesmith::runner::not_found))]
    RunnerNotFound {
        spec: String,
        #[help]
        help: String,
    },

    #[error("prefix `{name}` could not be found")]
    #[diagnostic(code(winesmith::prefix::not_found))]
    PrefixNotFound {
        name: String,
        #[help]
        help: String,
    },

    #[error("breaking structural drift on prefix `{name}`: {reason}")]
    #[diagnostic(code(winesmith::prefix::drift))]
    PrefixDrift {
        name: String,
        reason: String,
        #[help]
        help: String,
    },

    #[error("prefix provisioning failed for `{prefix}`: {reason}")]
    #[diagnostic(code(winesmith::prefix::provision))]
    PrefixProvision {
        prefix: PathBuf,
        reason: String,
        #[help]
        help: Option<String>,
    },

    #[error("display mode `{mode}` failed: {reason}")]
    #[diagnostic(code(winesmith::exec::display))]
    DisplayError {
        mode: String,
        reason: String,
        #[help]
        help: Option<String>,
    },

    #[error("toolchain recipe `{recipe}` failed: {reason}")]
    #[diagnostic(code(winesmith::recipe::provision))]
    RecipeError {
        recipe: String,
        reason: String,
        #[help]
        help: Option<String>,
    },

    #[error("command `{feature}` is scheduled for {phase} and is not implemented yet")]
    #[diagnostic(
        code(winesmith::unimplemented),
        help(
            "See documentation/content/decision-record/006-requirements.md for the phase roadmap."
        )
    )]
    NotImplemented { feature: String, phase: String },

    #[error("child process exited with status code {code}")]
    #[diagnostic(code(winesmith::exec::child_exit))]
    ChildExit { code: u8 },
}

pub type Result<T> = std::result::Result<T, WinesmithError>;

impl WinesmithError {
    /// Maps each domain error variant to its documented process exit code.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::ManifestNotFound { .. }
            | Self::TomlParse(_)
            | Self::ManifestValidation(_)
            | Self::UnknownTarget { .. }
            | Self::UnknownTask { .. }
            | Self::InvalidCliArg { .. }
            | Self::PrefixNotFound { .. }
            | Self::PrefixDrift { .. } => exit_codes::CONFIG_OR_CLI,

            Self::LockfileMissing { .. }
            | Self::LockfileMismatch { .. }
            | Self::InvalidSha256 { .. }
            | Self::ChecksumMismatch { .. } => exit_codes::LOCKFILE_OR_INTEGRITY,

            Self::ProcessGuardBlocked { .. } => exit_codes::GUARD_BLOCKED,

            Self::ChildExit { code } => *code,

            Self::TemplateRender { .. }
            | Self::Io { .. }
            | Self::HttpRequest { .. }
            | Self::ArchiveExtract { .. }
            | Self::RunnerNotFound { .. }
            | Self::PrefixProvision { .. }
            | Self::DisplayError { .. }
            | Self::RecipeError { .. }
            | Self::NotImplemented { .. } => exit_codes::RUNTIME,
        }
    }

    /// Builds a `TomlParse` diagnostic from a `toml::de::Error` and raw source text.
    pub fn from_toml_de(path: PathBuf, raw: String, err: &toml::de::Error) -> Self {
        let span = err
            .span()
            .map(|r| SourceSpan::new(r.start.into(), r.end.saturating_sub(r.start)));
        let reason = err.message().to_string();
        let named = NamedSource::new(path.display().to_string(), raw);
        Self::TomlParse(Box::new(TomlParseError {
            path,
            reason,
            src: named,
            span,
            help: Some(
                "Check field names, types, and TOML syntax against the winesmith.toml schema."
                    .to_string(),
            ),
        }))
    }

    /// Builds a `ManifestValidation` diagnostic, optionally highlighting `needle` in `raw`.
    pub fn validation(
        path: PathBuf,
        raw: Option<&str>,
        needle: Option<&str>,
        message: impl Into<String>,
        label: impl Into<String>,
        help: Option<String>,
    ) -> Self {
        let (src, span) = match raw {
            Some(content) => {
                let found = needle.and_then(|n| {
                    content
                        .find(n)
                        .map(|idx| SourceSpan::new(idx.into(), n.len()))
                });
                (
                    Some(NamedSource::new(
                        path.display().to_string(),
                        content.to_string(),
                    )),
                    found,
                )
            }
            None => (None, None),
        };

        Self::ManifestValidation(Box::new(ManifestValidationError {
            path,
            message: message.into(),
            src,
            span,
            label: label.into(),
            help,
        }))
    }
}
