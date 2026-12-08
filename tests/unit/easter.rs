use std::collections::BTreeMap;
use std::fs;

use tempfile::TempDir;
use winesmith::cli::{Cli, extract_nostalgic_win_from_clap};
use winesmith::config::{CliOverrides, LoadOptions, load};
use winesmith::easter::{
    InteractiveSurface, SecretCommand, UtcDate, easter_eggs_enabled_with,
    extract_nostalgic_from_error, nostalgic_windows_tip, render_secret, render_version,
    select_interactive_note, utc_date_from_unix_secs,
};
use winesmith::error::WinesmithError;
use winesmith::term::{ColorSupport, detect_color_support_with, rainbow};

fn env_lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl FnMut(&str) -> Option<String> + 'a {
    move |key| {
        pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| (*v).to_string())
    }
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
fn color_detection_respects_tty_no_color_and_depth_hints() {
    assert_eq!(
        detect_color_support_with(false, env_lookup(&[("COLORTERM", "truecolor")])),
        ColorSupport::None
    );

    assert_eq!(
        detect_color_support_with(
            true,
            env_lookup(&[
                ("NO_COLOR", "1"),
                ("CLICOLOR_FORCE", "1"),
                ("COLORTERM", "truecolor")
            ])
        ),
        ColorSupport::None
    );

    // Empty NO_COLOR must not disable color per no-color.org spec
    assert_eq!(
        detect_color_support_with(
            true,
            env_lookup(&[("NO_COLOR", ""), ("COLORTERM", "truecolor")])
        ),
        ColorSupport::TrueColor
    );

    assert_eq!(
        detect_color_support_with(
            true,
            env_lookup(&[("CLICOLOR", "0"), ("TERM", "xterm-256color")])
        ),
        ColorSupport::None
    );

    assert_eq!(
        detect_color_support_with(true, env_lookup(&[("TERM", "dumb")])),
        ColorSupport::None
    );

    assert_eq!(
        detect_color_support_with(
            false,
            env_lookup(&[("CLICOLOR_FORCE", "1"), ("TERM", "xterm-256color")])
        ),
        ColorSupport::Ansi256
    );

    assert_eq!(
        detect_color_support_with(false, env_lookup(&[("FORCE_COLOR", "3")])),
        ColorSupport::TrueColor
    );

    assert_eq!(
        detect_color_support_with(true, env_lookup(&[("KITTY_WINDOW_ID", "1")])),
        ColorSupport::TrueColor
    );

    assert_eq!(
        detect_color_support_with(true, env_lookup(&[("TERM", "xterm")])),
        ColorSupport::Ansi16
    );
}

#[test]
fn version_and_rainbow_preserve_text_across_all_color_modes() {
    let expected = format!(
        "{} {} created by João V. Farias",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(render_version(ColorSupport::None), expected);
    assert!(!render_version(ColorSupport::None).contains('\x1b'));

    for mode in [
        ColorSupport::Ansi16,
        ColorSupport::Ansi256,
        ColorSupport::TrueColor,
    ] {
        let rendered = render_version(mode);
        assert!(rendered.contains("\x1b[1m"));
        assert!(rendered.ends_with("\x1b[0m"));
        assert_eq!(strip_ansi(&rendered), expected);
    }

    assert_eq!(rainbow("   ", ColorSupport::TrueColor), "   ");
    assert_eq!(
        rainbow("A", ColorSupport::TrueColor),
        "\x1b[38;2;235;77;75mA\x1b[0m"
    );
}

#[test]
fn secret_commands_strip_cleanly_to_concise_plain_lines() {
    for cmd in [
        SecretCommand::Vintage,
        SecretCommand::Toast,
        SecretCommand::Anvil,
    ] {
        let plain = render_secret(cmd, ColorSupport::None);
        assert!(!plain.contains('\x1b'));
        assert!(!plain.contains('\n'));
        for mode in [
            ColorSupport::Ansi16,
            ColorSupport::Ansi256,
            ColorSupport::TrueColor,
        ] {
            let styled = render_secret(cmd, mode);
            assert!(styled.contains('\x1b'));
            assert_eq!(strip_ansi(&styled), plain);
        }
    }
}

#[test]
fn nostalgic_tips_match_legacy_windows_inputs_and_real_errors() {
    for legacy in [
        "win31", "3.1", "dos", "win95", "95", "WIN98", "winme", "win2000", "nt4", "winxp", "xp",
        "vista", "win8", "8.1",
    ] {
        assert!(
            nostalgic_windows_tip(legacy).is_some(),
            "expected tip for `{legacy}`"
        );
    }

    assert!(nostalgic_windows_tip("win7").is_none());
    assert!(nostalgic_windows_tip("win99").is_none());

    // Verify TOML parse error extraction against serde/toml formatting
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("winesmith.toml"),
        "[windows]\nversion = \"win95\"\n",
    )
    .unwrap();
    let toml_err = load(&LoadOptions {
        cwd: tmp.path().to_path_buf(),
        manifest_path: None,
        user_config_path: None,
        env_vars: BTreeMap::new(),
        cli: CliOverrides::default(),
    })
    .unwrap_err();
    assert_eq!(
        extract_nostalgic_from_error(&toml_err).as_deref(),
        Some("win95")
    );

    // Verify WINESMITH_WIN extraction
    let env_err = WinesmithError::InvalidCliArg {
        arg: "WINESMITH_WIN".to_string(),
        reason: "unsupported Windows version `vista` (expected `win7`, `win10`, or `win11`)"
            .to_string(),
        help: None,
    };
    assert_eq!(
        extract_nostalgic_from_error(&env_err).as_deref(),
        Some("vista")
    );

    // Verify clap `--win` extraction
    let clap_err = Cli::build_command()
        .try_get_matches_from(["winesmith", "exec", "--win", "winxp", "--", "cmd"])
        .unwrap_err();
    assert_eq!(
        extract_nostalgic_win_from_clap(&clap_err).as_deref(),
        Some("winxp")
    );
}

#[test]
fn utc_date_conversion_handles_epoch_leap_days_and_programmers_day() {
    assert_eq!(
        utc_date_from_unix_secs(0),
        UtcDate {
            year: 1970,
            month: 1,
            day: 1,
            day_of_year: 1,
        }
    );

    // 2024-09-12 00:00:00 UTC (leap year, day 256)
    assert_eq!(
        utc_date_from_unix_secs(1_726_099_200),
        UtcDate {
            year: 2024,
            month: 9,
            day: 12,
            day_of_year: 256,
        }
    );

    // 2026-09-13 00:00:00 UTC (non-leap year, day 256)
    assert_eq!(
        utc_date_from_unix_secs(1_789_257_600),
        UtcDate {
            year: 2026,
            month: 9,
            day: 13,
            day_of_year: 256,
        }
    );

    // 2026-12-08 00:00:00 UTC
    assert_eq!(
        utc_date_from_unix_secs(1_796_688_000),
        UtcDate {
            year: 2026,
            month: 12,
            day: 8,
            day_of_year: 342,
        }
    );
}

#[test]
fn interactive_notes_are_deterministic_and_respect_opt_out() {
    let normal_day = UtcDate {
        year: 2026,
        month: 12,
        day: 8,
        day_of_year: 342,
    };
    let adr_day = UtcDate {
        year: 2026,
        month: 12,
        day: 2,
        day_of_year: 336,
    };

    assert!(!easter_eggs_enabled_with(env_lookup(&[(
        "WINESMITH_NO_EASTER_EGGS",
        "1"
    )])));
    assert_eq!(
        select_interactive_note(
            InteractiveSurface::Doctor,
            adr_day,
            ColorSupport::None,
            env_lookup(&[
                ("WINESMITH_NO_EASTER_EGGS", "1"),
                ("WINESMITH_SOMMELIER", "1")
            ]),
        ),
        None
    );

    // Sommelier overrides date and terminal across all eligible surfaces
    for surface in [
        InteractiveSurface::Init,
        InteractiveSurface::Setup,
        InteractiveSurface::Doctor,
        InteractiveSurface::Shell,
    ] {
        let note = select_interactive_note(
            surface,
            adr_day,
            ColorSupport::None,
            env_lookup(&[("WINESMITH_SOMMELIER", "1"), ("TERM", "xterm-kitty")]),
        )
        .unwrap();
        assert!(note.starts_with("Sommelier note:"));
    }

    // Special date fires on Init/Setup/Doctor/Shell
    let date_note = select_interactive_note(
        InteractiveSurface::Setup,
        adr_day,
        ColorSupport::None,
        env_lookup(&[]),
    )
    .unwrap();
    assert!(date_note.contains("Winesmith Day"));

    // Terminal wink fires on Doctor/Shell, not Init/Setup on normal days
    let kitty_note = select_interactive_note(
        InteractiveSurface::Doctor,
        normal_day,
        ColorSupport::None,
        env_lookup(&[("TERM", "xterm-kitty")]),
    )
    .unwrap();
    assert!(kitty_note.contains("Purrfect claws"));
    assert_eq!(
        select_interactive_note(
            InteractiveSurface::Setup,
            normal_day,
            ColorSupport::None,
            env_lookup(&[("TERM", "xterm-kitty")]),
        ),
        None
    );

    // Generic terminal falls back to concise Forge note on Doctor/Shell and None on Init/Setup
    let doctor_default = select_interactive_note(
        InteractiveSurface::Doctor,
        normal_day,
        ColorSupport::None,
        env_lookup(&[("TERM", "xterm-256color")]),
    )
    .unwrap();
    assert!(doctor_default.starts_with("Forge note:"));
    assert_eq!(
        select_interactive_note(
            InteractiveSurface::Init,
            normal_day,
            ColorSupport::None,
            env_lookup(&[("TERM", "xterm-256color")]),
        ),
        None
    );
}

type TerminalCase<'a> = (&'a [(&'a str, &'a str)], &'a str, &'a str);

const TERMINAL_CASES: &[TerminalCase<'static>] = &[
    (
        &[("TERM", "xterm-kitty")],
        "Purrfect claws",
        "\x1b[38;2;75;190;220m",
    ),
    (
        &[("TERM", "xterm-ghostty")],
        "ghost VM",
        "\x1b[38;2;145;155;245m",
    ),
    (
        &[("WEZTERM_PANE", "0")],
        "Wez approves",
        "\x1b[38;2;185;125;235m",
    ),
    (
        &[("TERM", "foot-extra")],
        "right foot",
        "\x1b[38;2;95;200;145m",
    ),
    (
        &[("ALACRITTY_WINDOW_ID", "42")],
        "with alacrity",
        "\x1b[38;2;240;135;65m",
    ),
    (
        &[("TERM_PROGRAM", "WarpTerminal")],
        "time warp",
        "\x1b[38;2;90;205;215m",
    ),
    (
        &[("TERM_PROGRAM", "Tabby")],
        "neat tabby",
        "\x1b[38;2;235;115;155m",
    ),
    (
        &[("TERM", "st-256color")],
        "suckless",
        "\x1b[38;2;130;150;175m",
    ),
    (
        &[("PTYXIS_VERSION", "49.1")],
        "Unfolding containers",
        "\x1b[38;2;110;185;235m",
    ),
    (
        &[("TILIX_ID", "1234")],
        "Tiling panes",
        "\x1b[38;2;85;195;165m",
    ),
    (
        &[("TERMINATOR_UUID", "urn:uuid:1")],
        "terminate flaky builds",
        "\x1b[38;2;230;85;85m",
    ),
    (
        &[("COLORTERM", "xfce4-terminal")],
        "Light as a mouse",
        "\x1b[38;2;65;170;225m",
    ),
    (
        &[("KONSOLE_VERSION", "240202")],
        "at the console",
        "\x1b[38;2;75;155;240m",
    ),
    (
        &[("GNOME_TERMINAL_SCREEN", "/org/gnome/Terminal/screen/1")],
        "garden gnomes",
        "\x1b[38;2;120;165;230m",
    ),
];

#[test]
fn terminal_winks_cover_all_supported_emulators_with_signature_colors() {
    let normal_day = UtcDate {
        year: 2026,
        month: 12,
        day: 8,
        day_of_year: 342,
    };

    for &(env_vars, expected_text, expected_rgb) in TERMINAL_CASES {
        let plain = select_interactive_note(
            InteractiveSurface::Doctor,
            normal_day,
            ColorSupport::None,
            env_lookup(env_vars),
        )
        .unwrap_or_else(|| panic!("expected wink for {env_vars:?}"));
        assert!(
            plain.contains(expected_text),
            "got `{plain}` for {env_vars:?}"
        );
        assert!(
            !plain.contains("detected") && !plain.contains(':'),
            "terminal wink must stay natural without label/colon prefix: `{plain}`"
        );

        let colored = select_interactive_note(
            InteractiveSurface::Shell,
            normal_day,
            ColorSupport::TrueColor,
            env_lookup(env_vars),
        )
        .unwrap();
        assert!(
            colored.starts_with(expected_rgb),
            "got `{colored}` for {env_vars:?}"
        );
        assert_eq!(strip_ansi(&colored), plain);

        assert_eq!(
            select_interactive_note(
                InteractiveSurface::Init,
                normal_day,
                ColorSupport::None,
                env_lookup(env_vars),
            ),
            None
        );
    }
}

#[test]
fn terminal_winks_prioritize_standalone_emulators_and_avoid_substrings() {
    let normal_day = UtcDate {
        year: 2026,
        month: 12,
        day: 8,
        day_of_year: 342,
    };

    let nested_alacritty = select_interactive_note(
        InteractiveSurface::Doctor,
        normal_day,
        ColorSupport::None,
        env_lookup(&[
            ("KONSOLE_VERSION", "240202"),
            ("GNOME_TERMINAL_SCREEN", "/org/gnome/Terminal/screen/1"),
            ("ALACRITTY_WINDOW_ID", "7"),
        ]),
    )
    .unwrap();
    assert!(nested_alacritty.contains("with alacrity"));

    let nested_st = select_interactive_note(
        InteractiveSurface::Shell,
        normal_day,
        ColorSupport::None,
        env_lookup(&[("TILIX_ID", "1"), ("TERM", "st-256color")]),
    )
    .unwrap();
    assert!(nested_st.contains("suckless"));

    let non_st = select_interactive_note(
        InteractiveSurface::Doctor,
        normal_day,
        ColorSupport::None,
        env_lookup(&[("TERM", "fast-term")]),
    )
    .unwrap();
    assert!(non_st.starts_with("Forge note:"));
}
