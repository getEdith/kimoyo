use std::io::{self, IsTerminal as _, Write as _};
use std::sync::Once;

use anyhow::{Context, Result};
use crossterm::{cursor, execute, terminal};

use crate::registry::Tool;
use crate::spec::Invalid;

mod graphics;
mod keys;
mod markdown;
mod system;
mod viewer;

pub fn tools() -> Vec<Tool> {
    let mut tools = Vec::new();
    tools.extend(viewer::tools());
    tools.extend(markdown::tools());
    tools.extend(keys::tools());
    tools.extend(system::tools());
    tools
}

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Invalid(message.into()))
}

pub fn unsupported(message: impl Into<String>) -> anyhow::Error {
    crate::spec::unsupported(message)
}

pub fn require_terminal(name: &str, interactive: bool) -> Result<()> {
    let output = io::stdout().is_terminal();
    let input = !interactive || io::stdin().is_terminal();
    if output && input {
        Ok(())
    } else {
        Err(invalid(format!(
            "{name} draws in a terminal and needs one for its output{}",
            if interactive { " and keyboard" } else { "" }
        )))
    }
}

pub struct RawMode {
    alternate: bool,
}

impl RawMode {
    pub fn enter(alternate: bool) -> Result<Self> {
        restore_on_panic();
        terminal::enable_raw_mode().context("failed to switch the terminal to raw mode")?;
        let guard = Self { alternate };
        if alternate {
            execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)
                .context("failed to open the full-screen view")?;
        }
        Ok(guard)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        restore(self.alternate);
    }
}

fn restore(alternate: bool) {
    let mut stdout = io::stdout();
    if alternate {
        drop(execute!(
            stdout,
            cursor::Show,
            terminal::LeaveAlternateScreen
        ));
    }
    drop(terminal::disable_raw_mode());
    drop(stdout.flush());
}

fn restore_on_panic() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if terminal::is_raw_mode_enabled().unwrap_or(false) {
                restore(true);
            }
            previous(info);
        }));
    });
}
