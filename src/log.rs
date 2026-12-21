//! Logging and error reports, both to standard error.

// -- STL IMPORTS

use std::io::IsTerminal;
use std::{env, io};

// -- CRATE IMPORTS

use color_eyre::config::{HookBuilder, Theme};
use color_eyre::eyre::Result;

use tracing::Level;

use tracing_subscriber::filter::{ParseError, Targets};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, fmt};

/// Installs the error reports and the log. Neither has colors if it does not go to a terminal.
///
/// `RUST_LOG` controls the level of the log, which is `info` without it. Debug builds also log
/// the place in the code.
pub fn install() -> Result<()> {
    let is_terminal = io::stderr().is_terminal();
    let theme = if is_terminal { Theme::dark() } else { Theme::new() };
    HookBuilder::default().theme(theme).install()?;

    let filter = parse_filter(env::var("RUST_LOG").ok().as_deref());
    let layer = fmt::layer()
        .with_writer(io::stderr)
        .with_ansi(is_terminal)
        .with_file(cfg!(debug_assertions))
        .with_line_number(cfg!(debug_assertions))
        .with_target(false)
        .with_filter(filter.as_ref().map_or_else(|_| default_filter(), Clone::clone));
    let registry = tracing_subscriber::registry().with(layer);
    #[cfg(all(debug_assertions, feature = "tokio-console"))]
    let registry = registry.with(console_subscriber::spawn());
    registry.try_init()?;
    if let Err(error) = filter {
        tracing::warn!("Ignored RUST_LOG, which is not valid: {error}");
    }
    Ok(())
}

/// Reads a filter such as `info` or `bluetooth_timeout=debug,zbus=warn`. One that is missing or
/// empty is the default.
fn parse_filter(text: Option<&str>) -> Result<Targets, ParseError> {
    match text {
        None | Some("") => Ok(default_filter()),
        Some(text) => text.parse(),
    }
}

/// Everything from `info` on.
fn default_filter() -> Targets {
    Targets::new().with_default(Level::INFO)
}

#[cfg(test)]
#[path = "../tests/log.rs"]
mod tests;
