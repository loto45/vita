use std::env;
use std::io::IsTerminal;

use serde::Serialize;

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
