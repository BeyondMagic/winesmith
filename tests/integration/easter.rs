use std::fs;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn winesmith_cmd() -> Command {
    assert_cmd::cargo::cargo_bin_cmd!("winesmith")
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for code_ch in chars.by_ref() {
                if code_ch.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[test]
fn version_prints_plain_credit_when_piped_and_rainbow_when_forced() {
    let expected = format!(
        "{} {} created by João V. Farias",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );

    let plain_out = winesmith_cmd()
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR")
        .env_remove("NO_COLOR")
        .arg("--version")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let plain = String::from_utf8(plain_out).unwrap();
    assert_eq!(plain.trim_end_matches('\n'), expected);
    assert!(!plain.contains('\x1b'));

    let forced_out = winesmith_cmd()
        .env_remove("NO_COLOR")
        .env("CLICOLOR_FORCE", "1")
        .env("COLORTERM", "truecolor")
        .arg("--version")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let forced = String::from_utf8(forced_out).unwrap();
    assert!(forced.contains("\x1b[1m"));
    assert!(forced.contains("\x1b[38;2;"));
    assert_eq!(strip_ansi(forced.trim_end_matches('\n')), expected);

    let no_color_out = winesmith_cmd()
        .env("NO_COLOR", "1")
        .env("CLICOLOR_FORCE", "1")
        .env("COLORTERM", "truecolor")
        .arg("--version")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let no_color = String::from_utf8(no_color_out).unwrap();
    assert_eq!(no_color.trim_end_matches('\n'), expected);
    assert!(!no_color.contains('\x1b'));
}

#[test]
fn hidden_subcommands_are_omitted_from_help_and_nushell_but_run_cleanly() {
    let help = winesmith_cmd()
        .arg("--help")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let help_str = String::from_utf8(help).unwrap();
    for secret in ["vintage", "toast", "anvil"] {
        assert!(
            !help_str.contains(secret),
            "--help must not reveal hidden command `{secret}`"
        );
    }

    let nu = winesmith_cmd()
        .args(["completions", "nu"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let nu_str = String::from_utf8(nu).unwrap();
    for secret in ["vintage", "toast", "anvil"] {
        assert!(
            !nu_str.contains(secret),
            "Nushell completions must not reveal hidden command `{secret}`"
        );
    }

    for (sub, needle) in [
        ("vintage", "Cellar note:"),
        ("toast", "Cheers!"),
        ("anvil", "PE32+"),
    ] {
        let plain = winesmith_cmd()
            .env_remove("CLICOLOR_FORCE")
            .env_remove("FORCE_COLOR")
            .arg(sub)
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        let plain_str = String::from_utf8(plain).unwrap();
        assert!(plain_str.contains(needle));
        assert!(!plain_str.contains('\x1b'));

        let styled = winesmith_cmd()
            .env_remove("NO_COLOR")
            .env("CLICOLOR_FORCE", "1")
            .env("COLORTERM", "truecolor")
            .arg(sub)
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        let styled_str = String::from_utf8(styled).unwrap();
        assert!(styled_str.contains("\x1b["));
        assert_eq!(strip_ansi(&styled_str), plain_str);
    }
}

#[test]
fn piped_errors_and_json_commands_remain_clean_of_easter_eggs() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        "[windows]\nversion = \"win95\"\n",
    )
    .unwrap();

    // Non-TTY TOML failure keeps exit code 2 and avoids emitting Retro tips into piped stderr
    winesmith_cmd()
        .current_dir(tmp.path())
        .arg("config")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("winesmith.toml"))
        .stderr(predicate::str::contains("Retro tip:").not());

    // Non-TTY CLI `--win winxp` keeps exit code 2 without Retro tip noise
    winesmith_cmd()
        .args(["exec", "--win", "winxp", "--", "cmd"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Retro tip:").not());

    // `doctor --json` stays pure valid JSON even with sommelier + forced color set
    let valid_dir = TempDir::new().unwrap();
    fs::write(
        valid_dir.path().join("winesmith.toml"),
        "[project]\nname = \"egg-json\"\n",
    )
    .unwrap();
    let doctor_out = winesmith_cmd()
        .current_dir(valid_dir.path())
        .env("WINESMITH_SOMMELIER", "1")
        .env("CLICOLOR_FORCE", "1")
        .args(["doctor", "--json"])
        .assert()
        .get_output()
        .clone();
    let parsed: serde_json::Value = serde_json::from_slice(&doctor_out.stdout).unwrap();
    assert!(parsed.is_object());
    let doctor_stderr = String::from_utf8_lossy(&doctor_out.stderr);
    assert!(!doctor_stderr.contains("Sommelier note:"));
}
