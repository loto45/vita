use std::collections::BTreeMap;
use std::env;
use std::io::{IsTerminal, Write};
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use vita_store::{ProgressEvent, ProgressPhase};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[90m";
const BRAND: &str = "\x1b[1;92m";
const GREEN: &str = "\x1b[1;32m";
const CYAN: &str = "\x1b[36m";
const YELLOW: &str = "\x1b[1;33m";
const RED: &str = "\x1b[1;31m";

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    color: bool,
}

impl Theme {
    pub fn stdout() -> Self {
        Self {
            color: colors_enabled(std::io::stdout().is_terminal()),
        }
    }

    pub fn stderr() -> Self {
        Self {
            color: colors_enabled(std::io::stderr().is_terminal()),
        }
    }

    pub fn brand(self, text: &str) -> String {
        self.paint(BRAND, text)
    }

    pub fn bold(self, text: &str) -> String {
        self.paint(BOLD, text)
    }

    pub fn dim(self, text: &str) -> String {
        self.paint(DIM, text)
    }

    pub fn ok(self, text: &str) -> String {
        self.paint(GREEN, text)
    }

    pub fn accent(self, text: &str) -> String {
        self.paint(CYAN, text)
    }

    pub fn warn(self, text: &str) -> String {
        self.paint(YELLOW, text)
    }

    pub fn err(self, text: &str) -> String {
        self.paint(RED, text)
    }

    pub fn banner(self, title: &str, subtitle: &str) {
        let mark = self.brand("◆ vita");
        if subtitle.is_empty() {
            anstream::println!("{mark} {}", self.bold(title));
        } else {
            anstream::println!("{mark} {} {}", self.bold(title), self.dim(subtitle));
        }
    }

    pub fn step_ok(self, label: &str, detail: &str) {
        let icon = self.ok("✓");
        if detail.is_empty() {
            anstream::println!("  {icon} {label}");
        } else {
            anstream::println!("  {icon} {label} {}", self.dim(detail));
        }
    }

    pub fn step_info(self, label: &str, detail: &str) {
        let icon = self.accent("→");
        if detail.is_empty() {
            anstream::println!("  {icon} {label}");
        } else {
            anstream::println!("  {icon} {label} {}", self.dim(detail));
        }
    }

    pub fn step_warn(self, label: &str, detail: &str) {
        let icon = self.warn("!");
        if detail.is_empty() {
            anstream::println!("  {icon} {label}");
        } else {
            anstream::println!("  {icon} {label} {}", self.dim(detail));
        }
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("{code}{text}{RESET}")
        } else {
            text.to_string()
        }
    }
}

struct ProgressState {
    started: BTreeMap<String, Instant>,
    last_width: usize,
    active: bool,
}

pub struct ProgressRenderer {
    enabled: bool,
    theme: Theme,
    state: Mutex<ProgressState>,
}

impl ProgressRenderer {
    pub fn new(json: bool) -> Self {
        let enabled = !json && std::io::stderr().is_terminal();
        Self {
            enabled,
            theme: Theme::stderr(),
            state: Mutex::new(ProgressState {
                started: BTreeMap::new(),
                last_width: 0,
                active: false,
            }),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn handle(&self, event: &ProgressEvent) {
        if !self.enabled {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };

        let started_at = *state
            .started
            .entry(event.label.clone())
            .or_insert_with(Instant::now);

        let (styled, plain_len) = match event.phase {
            ProgressPhase::Downloading => {
                let elapsed_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(1);
                let speed_bps = if elapsed_ms >= 200 {
                    event.downloaded.saturating_mul(1000) / elapsed_ms
                } else {
                    0
                };
                let speed = if speed_bps > 0 {
                    format!("  {}/s", format_bytes(speed_bps))
                } else {
                    String::new()
                };

                if let Some(total) = event.total.filter(|size| *size > 0) {
                    let pct = event
                        .downloaded
                        .saturating_mul(100)
                        .min(total.saturating_mul(100))
                        / total;
                    let bar = render_bar(event.downloaded, total, 20);
                    let sizes = format!(
                        "{} / {}",
                        format_bytes(event.downloaded),
                        format_bytes(total)
                    );
                    let plain = format!("  ↓ {}  [{bar}] {pct:>3}%  {sizes}{speed}", event.label);
                    let colored = format!(
                        "  {} {}  [{}] {}  {}{}",
                        self.theme.accent("↓"),
                        self.theme.bold(&event.label),
                        self.theme.ok(&bar),
                        self.theme.accent(&format!("{pct:>3}%")),
                        self.theme.dim(&sizes),
                        self.theme.dim(&speed)
                    );
                    (colored, plain.chars().count())
                } else {
                    let size = format_bytes(event.downloaded);
                    let plain = format!("  ↓ {}  downloading  {size}{speed}", event.label);
                    let colored = format!(
                        "  {} {}  {}  {}{}",
                        self.theme.accent("↓"),
                        self.theme.bold(&event.label),
                        self.theme.dim("downloading"),
                        self.theme.accent(&size),
                        self.theme.dim(&speed)
                    );
                    (colored, plain.chars().count())
                }
            }
            ProgressPhase::Extracting => {
                let plain = format!("  ⚙ {}  verifying & extracting...", event.label);
                let colored = format!(
                    "  {} {}  {}",
                    self.theme.accent("⚙"),
                    self.theme.bold(&event.label),
                    self.theme.dim("verifying & extracting...")
                );
                (colored, plain.chars().count())
            }
            ProgressPhase::Done => {
                state.started.remove(&event.label);
                return;
            }
        };

        let pad = state.last_width.saturating_sub(plain_len);
        let padding = " ".repeat(pad);
        anstream::eprint!("\r{styled}{padding}");
        let _ = std::io::stderr().flush();
        state.last_width = plain_len;
        state.active = true;
    }

    pub fn finish(&self) {
        if !self.enabled {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.active {
            let blank = " ".repeat(state.last_width);
            anstream::eprint!("\r{blank}\r");
            let _ = std::io::stderr().flush();
            state.active = false;
            state.last_width = 0;
        }
    }
}

fn render_bar(downloaded: u64, total: u64, width: usize) -> String {
    let filled_u64 = downloaded
        .saturating_mul(width as u64)
        .min(total.saturating_mul(width as u64))
        / total;
    let filled = usize::try_from(filled_u64).unwrap_or(width).min(width);
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * 1024 * 1024;

    if bytes >= GIB {
        format_tenths(bytes, GIB, "GiB")
    } else if bytes >= MIB {
        format_tenths(bytes, MIB, "MiB")
    } else if bytes >= KIB {
        format_tenths(bytes, KIB, "KiB")
    } else {
        format!("{bytes} B")
    }
}

fn format_tenths(value: u64, unit: u64, suffix: &str) -> String {
    let whole = value / unit;
    let tenths = ((value % unit).saturating_mul(10)) / unit;
    format!("{whole}.{tenths} {suffix}")
}

fn colors_enabled(is_tty: bool) -> bool {
    if !is_tty {
        return false;
    }
    if env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if env::var("CLICOLOR").ok().as_deref() == Some("0") {
        return false;
    }
    if env::var("TERM").ok().as_deref() == Some("dumb") {
        return false;
    }
    true
}

pub fn print_json<T: Serialize>(value: &T) -> Result<(), String> {
    let rendered = serde_json::to_string_pretty(value)
        .map_err(|err| format!("json serialization failed: {err}"))?;
    println!("{rendered}");
    Ok(())
}

pub fn print_error(json: bool, message: &str) {
    if json {
        let payload = serde_json::json!({ "error": message });
        if let Ok(rendered) = serde_json::to_string_pretty(&payload) {
            eprintln!("{rendered}");
            return;
        }
    }
    let theme = Theme::stderr();
    anstream::eprintln!("{} {message}", theme.err("✗ error:"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_sizes_and_progress_bars() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(10 * 1024 * 1024), "10.0 MiB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GiB");
        assert_eq!(render_bar(50, 100, 10), "█████░░░░░");
        assert_eq!(render_bar(100, 100, 10), "██████████");
    }
}
