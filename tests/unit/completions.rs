use std::collections::BTreeMap;
use std::fs;

use tempfile::TempDir;
use winesmith::cli::{CompleteKind, InitTemplate};
use winesmith::commands::init::render_template;
use winesmith::completions::{complete_candidates, generate_nushell_script};
use winesmith::config::{CliOverrides, LoadOptions, load};

#[test]
fn init_templates_all_parse_and_validate_cleanly() {
    for template in [
        InitTemplate::Minimal,
        InitTemplate::Dotnet,
        InitTemplate::Python,
        InitTemplate::Packaging,
    ] {
        let tmp = TempDir::new().unwrap();
        let body = render_template(template, "SampleApp");
        fs::write(tmp.path().join("winesmith.toml"), body).unwrap();

        let resolved = load(&LoadOptions {
            cwd: tmp.path().to_path_buf(),
            manifest_path: None,
            user_config_path: None,
            env_vars: BTreeMap::new(),
            cli: CliOverrides::default(),
        })
        .unwrap_or_else(|err| panic!("template {template:?} failed validation: {err}"));

        assert_eq!(resolved.project_name, "SampleApp");
        assert!(!resolved.tasks.is_empty());
    }
}

#[test]
fn nushell_script_obeys_all_command_signature_and_long_flag_rules() {
    let script = generate_nushell_script();
    let lines: Vec<&str> = script.lines().collect();

    // 1. Verify all 7 query commands carry `@structured [--json] { from json }`
    for query_cmd in [
        r#"extern --strict "winesmith doctor""#,
        r#"extern --strict "winesmith env list""#,
        r#"extern --strict "winesmith env inspect""#,
        r#"extern --strict "winesmith runner list""#,
        r#"extern --strict "winesmith runner detect""#,
        r#"extern --strict "winesmith config""#,
        r#"extern --strict "winesmith tasks""#,
    ] {
        let idx = lines
            .iter()
            .position(|l| l.starts_with(query_cmd))
            .unwrap_or_else(|| panic!("missing `{query_cmd}` in generated Nushell script"));
        assert!(
            idx > 0 && lines[idx - 1].trim() == "@structured [--json] { from json }",
            "`{query_cmd}` must be annotated with `@structured [--json] {{ from json }}`"
        );
    }

    // 2. Verify `run` and `exec` are wrapped
    assert!(script.contains(r#"def --wrapped "winesmith run""#));
    assert!(script.contains(r#"def --wrapped "winesmith exec""#));

    // 3. Audit every signature block for explicit `->`, zero short flags, and comment shape
    let mut in_sig = false;
    for (idx, raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();

        if trimmed.starts_with("def ") || trimmed.starts_with("extern --strict ") {
            if trimmed.contains("[]") {
                assert!(
                    trimmed.contains("]: nothing -> "),
                    "line {} missing explicit `input -> output` type signature: {trimmed}",
                    idx + 1
                );
            } else {
                in_sig = true;
            }
            continue;
        }

        if in_sig {
            if trimmed.starts_with(']') {
                assert!(
                    trimmed.starts_with("]: nothing -> "),
                    "line {} missing explicit `input -> output` type signature: {trimmed}",
                    idx + 1
                );
                in_sig = false;
                continue;
            }

            // Must NOT contain short-flag aliases like `(-t)` or single-dash flags
            assert!(
                !trimmed.contains("(-"),
                "line {} contains forbidden short flag alias: {trimmed}",
                idx + 1
            );
            assert!(
                !trimmed.starts_with('-') || trimmed.starts_with("--"),
                "line {} contains forbidden single-dash flag: {trimmed}",
                idx + 1
            );

            // Must have exactly one space before `#`, start with capital letter, end with `.`
            let (left, comment) = trimmed.split_once(" # ").unwrap_or_else(|| {
                panic!("line {} missing ` # ` inline comment: {trimmed}", idx + 1)
            });
            assert!(
                !left.ends_with(' '),
                "line {} must have exactly one space before `#`: {trimmed}",
                idx + 1
            );
            assert!(
                comment
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase()),
                "line {} comment must begin with a capital letter: {trimmed}",
                idx + 1
            );
            assert!(
                comment.ends_with('.'),
                "line {} comment must end with a period: {trimmed}",
                idx + 1
            );
        }
    }
}

#[test]
fn complete_toolchains_returns_all_builtin_prefixes() {
    let items = complete_candidates(CompleteKind::Toolchains, None);
    let values: Vec<&str> = items.iter().map(|i| i.value.as_str()).collect();
    assert_eq!(values, vec!["dotnet@", "python@", "inno@", "nsis@"]);
    assert!(items.iter().all(|i| !i.description.is_empty()));
}
