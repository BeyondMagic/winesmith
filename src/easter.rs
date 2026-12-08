use std::io::IsTerminal;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Result, WinesmithError};
use crate::term::{self, ColorSupport};

/// Hidden subcommand variants omitted from `--help` and Nushell completions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretCommand {
    Vintage,
    Toast,
    Anvil,
}

/// Interactive CLI surfaces eligible for deterministic terminal notes on `stderr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractiveSurface {
    Init,
    Setup,
    Doctor,
    Shell,
}

/// Civil UTC calendar date with 1-based month, day, and day-of-year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub day_of_year: u16,
}

/// Formats `winesmith <version> created by João V. Farias` with bold + rainbow styling when supported.
pub fn render_version(color: ColorSupport) -> String {
    let pkg = env!("CARGO_PKG_NAME");
    let ver = env!("CARGO_PKG_VERSION");
    let head = term::bold(&format!("{pkg} {ver}"), color);
    let author = term::rainbow("João V. Farias", color);
    format!("{head} created by {author}")
}

/// Executes a hidden subcommand and prints its concise line to `stdout`.
pub fn run_secret(cmd: SecretCommand) -> Result<()> {
    let color = term::stdout_color_support();
    println!("{}", render_secret(cmd, color));
    Ok(())
}

/// Formats the concise output line for a hidden subcommand.
pub fn render_secret(cmd: SecretCommand, color: ColorSupport) -> String {
    match cmd {
        SecretCommand::Vintage => {
            let lead = term::fg("Cellar note:", (190, 55, 95), 161, 35, color);
            let tail = term::fg("zero VMs.", (225, 185, 95), 179, 33, color);
            format!("{lead} aged in reproducible Wine prefixes, bottled on Linux, {tail}")
        }
        SecretCommand::Toast => {
            let lead = term::bold(&term::fg("Cheers!", (240, 175, 65), 214, 33, color), color);
            let green = term::fg("green", (80, 195, 120), 77, 32, color);
            format!("{lead} Here is to {green} Windows builds without touching a VM.")
        }
        SecretCommand::Anvil => {
            let lead = term::fg("Forging", (240, 120, 55), 208, 31, color);
            let pe = term::fg("PE32+", (75, 190, 220), 44, 36, color);
            format!("{lead} {pe} binaries over raw syscalls, no hypervisor required.")
        }
    }
}

/// Returns a concise nostalgic hint when an invalid Windows version references a legacy release.
pub fn nostalgic_windows_tip(raw_version: &str) -> Option<&'static str> {
    match raw_version.trim().to_ascii_lowercase().as_str() {
        "win31" | "win3.1" | "3.1" | "win16" | "dos" | "msdos" => {
            Some("Retro tip: 16-bit floppies stay in the museum; try win7, win10, or win11.")
        }
        "win95" | "95" => {
            Some("Retro tip: Start Me Up! Winesmith only forges win7, win10, or win11.")
        }
        "win98" | "98" | "win98se" | "98se" => {
            Some("Retro tip: Second Edition nostalgia noted; pick win7, win10, or win11.")
        }
        "winme" | "me" => {
            Some("Retro tip: Bold choice invoking Millennium Edition; use win7, win10, or win11.")
        }
        "win2000" | "win2k" | "2000" | "nt4" | "nt" => {
            Some("Retro tip: Workstation NT stays archived; choose win7, win10, or win11.")
        }
        "winxp" | "xp" => {
            Some("Retro tip: Bliss wallpaper not included; use win7, win10, or win11.")
        }
        "vista" | "winvista" => {
            Some("Retro tip: Aero glass cracked on the anvil; target win7, win10, or win11.")
        }
        "win8" | "win8.1" | "8" | "8.1" => {
            Some("Retro tip: Metro tiles skipped; jump straight to win7, win10, or win11.")
        }
        _ => None,
    }
}

/// Extracts an invalid Windows version token from `WinesmithError` when applicable.
pub fn extract_nostalgic_from_error(err: &WinesmithError) -> Option<String> {
    match err {
        WinesmithError::InvalidCliArg { arg, reason, .. }
            if arg == "WINESMITH_WIN" && reason.contains("unsupported Windows version") =>
        {
            extract_delimited_token(reason)
        }
        WinesmithError::TomlParse(parse_err)
            if parse_err
                .reason
                .contains("expected one of `win7`, `win10`, `win11`") =>
        {
            extract_delimited_token(&parse_err.reason)
        }
        _ => None,
    }
}

/// Emits a nostalgic hint to `stderr` only on interactive TTYs when easter eggs are enabled.
pub fn maybe_emit_nostalgic_hint(raw_version: &str, quiet: bool) {
    if quiet
        || !std::io::stderr().is_terminal()
        || !easter_eggs_enabled_with(|k| std::env::var(k).ok())
    {
        return;
    }

    if let Some(tip) = nostalgic_windows_tip(raw_version) {
        let color = term::stderr_color_support();
        eprintln!("{}", term::fg(tip, (218, 175, 45), 179, 33, color));
    }
}

/// Emits a deterministic interactive note to `stderr` when on a TTY, not `--quiet`, and enabled.
pub fn maybe_emit_interactive(surface: InteractiveSurface, quiet: bool) {
    if quiet || !std::io::stderr().is_terminal() {
        return;
    }

    let date = current_utc_date();
    let color = term::stderr_color_support();
    if let Some(note) = select_interactive_note(surface, date, color, |k| std::env::var(k).ok()) {
        eprintln!("{note}");
    }
}

/// Selects a deterministic interactive `stderr` note based on surface, UTC date, and environment.
pub fn select_interactive_note<F>(
    surface: InteractiveSurface,
    date: UtcDate,
    color: ColorSupport,
    mut env: F,
) -> Option<String>
where
    F: FnMut(&str) -> Option<String>,
{
    if !easter_eggs_enabled_with(&mut env) {
        return None;
    }

    if env_truthy(env("WINESMITH_SOMMELIER").as_deref()) {
        return Some(term::fg(
            "Sommelier note: Aged in XDG_DATA_HOME with strict SHA-256 tannins.",
            (190, 55, 95),
            161,
            35,
            color,
        ));
    }

    if let Some(date_msg) = date_note(date) {
        return Some(term::fg(date_msg, (240, 175, 65), 214, 33, color));
    }

    if matches!(
        surface,
        InteractiveSurface::Doctor | InteractiveSurface::Shell
    ) {
        if let Some(wink) = terminal_wink(&mut env) {
            return Some(term::fg(
                wink.message,
                wink.rgb,
                wink.ansi256,
                wink.ansi16,
                color,
            ));
        }

        let default_msg = match surface {
            InteractiveSurface::Doctor => {
                "Forge note: Zero Windows VMs were harmed in this health check."
            }
            InteractiveSurface::Shell => {
                "Forge note: Entered Wine cmd.exe without touching a virtual machine."
            }
            InteractiveSurface::Init | InteractiveSurface::Setup => return None,
        };
        return Some(term::dim(default_msg, color));
    }

    None
}

/// Checks whether ambient easter eggs are active (disabled by truthy `WINESMITH_NO_EASTER_EGGS`).
pub fn easter_eggs_enabled_with<F>(mut env: F) -> bool
where
    F: FnMut(&str) -> Option<String>,
{
    !env_truthy(env("WINESMITH_NO_EASTER_EGGS").as_deref())
}

/// Converts seconds since `UNIX_EPOCH` into a `UtcDate`.
pub fn utc_date_from_unix_secs(secs: i64) -> UtcDate {
    let days = secs.div_euclid(86_400);
    civil_from_days(days)
}

fn current_utc_date() -> UtcDate {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    utc_date_from_unix_secs(secs)
}

fn civil_from_days(days_since_epoch: i64) -> UtcDate {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year_i64 = y + i64::from(m <= 2);

    let year = i32::try_from(year_i64).unwrap_or(1970);
    let month = u8::try_from(m).unwrap_or(1);
    let day = u8::try_from(d).unwrap_or(1);
    let day_of_year = compute_day_of_year(year, month, day);

    UtcDate {
        year,
        month,
        day,
        day_of_year,
    }
}

fn compute_day_of_year(year: i32, month: u8, day: u8) -> u16 {
    const CUM_DAYS: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let idx = usize::from(month.saturating_sub(1)).min(11);
    let leap_extra = u16::from(month > 2 && is_leap_year(year));
    CUM_DAYS[idx] + u16::from(day) + leap_extra
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn date_note(date: UtcDate) -> Option<&'static str> {
    if date.month == 4 && date.day == 1 {
        Some("Vintage note: April 1 reserve, 100% VM-free (also every other day).")
    } else if date.day_of_year == 256 {
        Some("Happy Programmer's Day (day 256). Keep your Wine registry clean.")
    } else if date.month == 12 && date.day == 2 {
        Some("Happy Winesmith Day (Dec 2): forging Windows builds since 2026-12-02.")
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy)]
struct TerminalWink {
    message: &'static str,
    rgb: (u8, u8, u8),
    ansi256: u8,
    ansi16: u8,
}

#[derive(Debug, Clone, Copy)]
enum TerminalKind {
    Kitty,
    Ghostty,
    WezTerm,
    Foot,
    Alacritty,
    Warp,
    Tabby,
    St,
    Ptyxis,
    Tilix,
    Terminator,
    XfceTerminal,
    Konsole,
    GnomeTerminal,
}

impl TerminalKind {
    const fn wink(self) -> TerminalWink {
        match self {
            Self::Kitty => TerminalWink {
                message: "Purrfect claws forging reproducible Windows prefixes.",
                rgb: (75, 190, 220),
                ansi256: 44,
                ansi16: 36,
            },
            Self::Ghostty => TerminalWink {
                message: "Not a single ghost VM haunting this Wine prefix.",
                rgb: (145, 155, 245),
                ansi256: 111,
                ansi16: 34,
            },
            Self::WezTerm => TerminalWink {
                message: "Wez approves of scripting Lua panes without touching a VM.",
                rgb: (185, 125, 235),
                ansi256: 140,
                ansi16: 35,
            },
            Self::Foot => TerminalWink {
                message: "Starting off on the right foot, light on Wayland and lighter without VMs.",
                rgb: (95, 200, 145),
                ansi256: 78,
                ansi16: 32,
            },
            Self::Alacritty => TerminalWink {
                message: "Compiling Windows binaries with alacrity, zero tabs or hypervisors.",
                rgb: (240, 135, 65),
                ansi256: 209,
                ansi16: 33,
            },
            Self::Warp => TerminalWink {
                message: "No time warp needed to compile classic Windows inside Linux.",
                rgb: (90, 205, 215),
                ansi256: 80,
                ansi16: 36,
            },
            Self::Tabby => TerminalWink {
                message: "A neat tabby keeping watch over SSH vaults and local Wine prefixes.",
                rgb: (235, 115, 155),
                ansi256: 211,
                ansi16: 35,
            },
            Self::St => TerminalWink {
                message: "Keep it suckless and forge from scratch without bloated VM images.",
                rgb: (130, 150, 175),
                ansi256: 103,
                ansi16: 36,
            },
            Self::Ptyxis => TerminalWink {
                message: "Unfolding containers smoothly beside a zero-VM Windows forge.",
                rgb: (110, 185, 235),
                ansi256: 75,
                ansi16: 36,
            },
            Self::Tilix => TerminalWink {
                message: "Tiling panes side by side over a rock-solid Wine lockfile.",
                rgb: (85, 195, 165),
                ansi256: 79,
                ansi16: 32,
            },
            Self::Terminator => TerminalWink {
                message: "Ready to terminate flaky builds across a neat grid of panes.",
                rgb: (230, 85, 85),
                ansi256: 203,
                ansi16: 31,
            },
            Self::XfceTerminal => TerminalWink {
                message: "Light as a mouse, dropping down fast without heavy hypervisor cheese.",
                rgb: (65, 170, 225),
                ansi256: 39,
                ansi16: 34,
            },
            Self::Konsole => TerminalWink {
                message: "Steady at the console with split views for every Windows target.",
                rgb: (75, 155, 240),
                ansi256: 33,
                ansi16: 34,
            },
            Self::GnomeTerminal => TerminalWink {
                message: "Tiny garden gnomes quietly polishing every Wine registry key.",
                rgb: (120, 165, 230),
                ansi256: 69,
                ansi16: 34,
            },
        }
    }
}

fn terminal_wink<F>(mut env: F) -> Option<TerminalWink>
where
    F: FnMut(&str) -> Option<String>,
{
    let has = |env_fn: &mut F, keys: &[&str]| -> bool {
        keys.iter()
            .any(|k| env_fn(k).is_some_and(|v| !v.trim().is_empty()))
    };

    let term = env("TERM").unwrap_or_default().trim().to_ascii_lowercase();
    let term_program = env("TERM_PROGRAM")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let colorterm = env("COLORTERM")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();

    let kind =
        if has(&mut env, &["KITTY_WINDOW_ID"]) || term.contains("kitty") || term_program == "kitty"
        {
            TerminalKind::Kitty
        } else if has(&mut env, &["GHOSTTY_RESOURCES_DIR"])
            || term.contains("ghostty")
            || term_program == "ghostty"
        {
            TerminalKind::Ghostty
        } else if has(&mut env, &["WEZTERM_PANE", "WEZTERM_EXECUTABLE"])
            || term.contains("wezterm")
            || term_program == "wezterm"
        {
            TerminalKind::WezTerm
        } else if has(&mut env, &["FOOT_SERVER"])
            || term == "foot"
            || term.starts_with("foot-")
            || term_program == "foot"
        {
            TerminalKind::Foot
        } else if has(
            &mut env,
            &["ALACRITTY_WINDOW_ID", "ALACRITTY_SOCKET", "ALACRITTY_LOG"],
        ) || term == "alacritty"
            || term.starts_with("alacritty-")
            || term_program == "alacritty"
        {
            TerminalKind::Alacritty
        } else if has(&mut env, &["WARP_IS_LOCAL_SHELL_SESSION"])
            || matches!(term_program.as_str(), "warpterminal" | "warp")
        {
            TerminalKind::Warp
        } else if has(&mut env, &["TABBY_CONFIG_DIRECTORY"]) || term_program == "tabby" {
            TerminalKind::Tabby
        } else if term == "st" || term.starts_with("st-") || term_program == "st" {
            TerminalKind::St
        } else if has(&mut env, &["PTYXIS_VERSION", "PTYXIS_PROFILE"]) || term_program == "ptyxis" {
            TerminalKind::Ptyxis
        } else if has(&mut env, &["TILIX_ID"]) || term_program == "tilix" {
            TerminalKind::Tilix
        } else if has(&mut env, &["TERMINATOR_UUID", "TERMINATOR_DBUS_NAME"])
            || term_program == "terminator"
        {
            TerminalKind::Terminator
        } else if colorterm == "xfce4-terminal"
            || term == "xfce4-terminal"
            || term_program == "xfce4-terminal"
        {
            TerminalKind::XfceTerminal
        } else if has(
            &mut env,
            &[
                "KONSOLE_VERSION",
                "KONSOLE_DBUS_SESSION",
                "KONSOLE_DBUS_WINDOW",
            ],
        ) || term.starts_with("konsole")
            || term_program == "konsole"
        {
            TerminalKind::Konsole
        } else if has(
            &mut env,
            &["GNOME_TERMINAL_SCREEN", "GNOME_TERMINAL_SERVICE"],
        ) || term_program == "gnome-terminal"
        {
            TerminalKind::GnomeTerminal
        } else {
            return None;
        };

    Some(kind.wink())
}

fn env_truthy(val: Option<&str>) -> bool {
    val.map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| !v.is_empty() && v != "0" && v != "false" && v != "no" && v != "off")
}

fn extract_delimited_token(s: &str) -> Option<String> {
    for delim in ['`', '\''] {
        if let Some(start) = s.find(delim) {
            let rest = &s[start + 1..];
            if let Some(end) = rest.find(delim) {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}
