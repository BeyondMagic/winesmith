use std::fmt::Write as _;
use std::io::IsTerminal;

/// Detected terminal ANSI color capability for a single output stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSupport {
    None,
    Ansi16,
    Ansi256,
    TrueColor,
}

const RAINBOW_STOPS_RGB: [(u8, u8, u8); 7] = [
    (235, 77, 75),
    (240, 147, 43),
    (218, 175, 45),
    (76, 187, 110),
    (45, 175, 210),
    (130, 115, 235),
    (220, 95, 190),
];

const RAINBOW_STOPS_256: [u8; 10] = [196, 208, 214, 178, 77, 44, 39, 105, 170, 205];

const RAINBOW_STOPS_16: [u8; 6] = [31, 33, 32, 36, 34, 35];

/// Detects ANSI color support on `stdout`.
pub fn stdout_color_support() -> ColorSupport {
    detect_color_support_with(std::io::stdout().is_terminal(), |k| std::env::var(k).ok())
}

/// Detects ANSI color support on `stderr`.
pub fn stderr_color_support() -> ColorSupport {
    detect_color_support_with(std::io::stderr().is_terminal(), |k| std::env::var(k).ok())
}

/// Detects ANSI color support using an injected TTY flag and environment lookup.
pub fn detect_color_support_with<F>(is_tty: bool, mut env: F) -> ColorSupport
where
    F: FnMut(&str) -> Option<String>,
{
    if env("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return ColorSupport::None;
    }

    let clicolor_force = env("CLICOLOR_FORCE").is_some_and(|v| !v.is_empty() && v != "0");
    let force_color_raw = env("FORCE_COLOR").map(|v| v.trim().to_ascii_lowercase());
    let force_color = force_color_raw
        .as_deref()
        .is_some_and(|v| !v.is_empty() && v != "0" && v != "false");
    let forced = clicolor_force || force_color;

    if !forced {
        if !is_tty {
            return ColorSupport::None;
        }
        if env("CLICOLOR").is_some_and(|v| v.trim() == "0") {
            return ColorSupport::None;
        }
        if env("TERM").is_some_and(|v| v.trim().eq_ignore_ascii_case("dumb")) {
            return ColorSupport::None;
        }
    }

    if force_color_raw.as_deref() == Some("3") {
        return ColorSupport::TrueColor;
    }

    if env("COLORTERM").is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "truecolor" | "24bit"
        )
    }) {
        return ColorSupport::TrueColor;
    }

    if env("KITTY_WINDOW_ID").is_some_and(|v| !v.trim().is_empty())
        || env("WT_SESSION").is_some_and(|v| !v.trim().is_empty())
    {
        return ColorSupport::TrueColor;
    }

    if env("TERM_PROGRAM").is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "kitty"
                | "wezterm"
                | "ghostty"
                | "alacritty"
                | "iterm.app"
                | "vscode"
                | "hyper"
                | "rio"
                | "warp"
        )
    }) {
        return ColorSupport::TrueColor;
    }

    if let Some(term) = env("TERM") {
        let lower = term.trim().to_ascii_lowercase();
        if lower.contains("kitty")
            || lower.contains("alacritty")
            || lower.contains("ghostty")
            || lower.contains("wezterm")
            || lower.contains("direct")
        {
            return ColorSupport::TrueColor;
        }
        if lower.contains("256color") {
            return ColorSupport::Ansi256;
        }
    }

    if force_color_raw.as_deref() == Some("2") {
        return ColorSupport::Ansi256;
    }

    ColorSupport::Ansi16
}

/// Wraps `text` in ANSI bold when colors are enabled.
pub fn bold(text: &str, support: ColorSupport) -> String {
    if support == ColorSupport::None {
        text.to_string()
    } else {
        format!("\x1b[1m{text}\x1b[0m")
    }
}

/// Wraps `text` in ANSI dim styling when colors are enabled.
pub fn dim(text: &str, support: ColorSupport) -> String {
    if support == ColorSupport::None {
        text.to_string()
    } else {
        format!("\x1b[2m{text}\x1b[0m")
    }
}

/// Applies a foreground color matched to the detected `ColorSupport` level.
pub fn fg(text: &str, rgb: (u8, u8, u8), ansi256: u8, ansi16: u8, support: ColorSupport) -> String {
    match support {
        ColorSupport::None => text.to_string(),
        ColorSupport::Ansi16 => format!("\x1b[{ansi16}m{text}\x1b[0m"),
        ColorSupport::Ansi256 => format!("\x1b[38;5;{ansi256}m{text}\x1b[0m"),
        ColorSupport::TrueColor => format!("\x1b[38;2;{};{};{}m{text}\x1b[0m", rgb.0, rgb.1, rgb.2),
    }
}

/// Renders `text` with a per-character rainbow gradient when colors are enabled.
pub fn rainbow(text: &str, support: ColorSupport) -> String {
    if support == ColorSupport::None {
        return text.to_string();
    }

    let visible_count = text.chars().filter(|c| !c.is_whitespace()).count();
    if visible_count == 0 {
        return text.to_string();
    }

    let mut out = String::with_capacity(text.len() * 16);
    let mut visible_idx = 0usize;

    for ch in text.chars() {
        if ch.is_whitespace() {
            out.push(ch);
            continue;
        }

        match support {
            ColorSupport::None => out.push(ch),
            ColorSupport::Ansi16 => {
                let code = RAINBOW_STOPS_16[visible_idx % RAINBOW_STOPS_16.len()];
                let _ = write!(out, "\x1b[{code}m{ch}");
            }
            ColorSupport::Ansi256 => {
                let code = interpolate_256(visible_idx, visible_count);
                let _ = write!(out, "\x1b[38;5;{code}m{ch}");
            }
            ColorSupport::TrueColor => {
                let (r, g, b) = interpolate_rgb(visible_idx, visible_count);
                let _ = write!(out, "\x1b[38;2;{r};{g};{b}m{ch}");
            }
        }
        visible_idx += 1;
    }

    out.push_str("\x1b[0m");
    out
}

fn interpolate_256(idx: usize, count: usize) -> u8 {
    let max_pos = count.saturating_sub(1);
    if max_pos == 0 {
        return RAINBOW_STOPS_256[0];
    }
    let stop_idx = (idx * (RAINBOW_STOPS_256.len() - 1)) / max_pos;
    RAINBOW_STOPS_256[stop_idx.min(RAINBOW_STOPS_256.len() - 1)]
}

fn interpolate_rgb(idx: usize, count: usize) -> (u8, u8, u8) {
    let max_pos = count.saturating_sub(1);
    if max_pos == 0 {
        return RAINBOW_STOPS_RGB[0];
    }

    let segments = RAINBOW_STOPS_RGB.len() - 1;
    let scaled = idx * segments;
    let seg = (scaled / max_pos).min(segments - 1);
    let rem = scaled - seg * max_pos;

    let (r0, g0, b0) = RAINBOW_STOPS_RGB[seg];
    let (r1, g1, b1) = RAINBOW_STOPS_RGB[seg + 1];

    let lerp = |a: u8, b: u8| -> u8 {
        let val = (usize::from(a) * (max_pos - rem) + usize::from(b) * rem) / max_pos;
        u8::try_from(val).unwrap_or(u8::MAX)
    };

    (lerp(r0, r1), lerp(g0, g1), lerp(b0, b1))
}
