//! Logging and error reports, both to standard error.

// -- STL IMPORTS

use std::io;
use std::io::IsTerminal;

// -- CRATE IMPORTS

use color_eyre::config::{HookBuilder, Theme};
use color_eyre::eyre::Result;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

/// Installs the error reports and the log. Neither has colors if it does not go to a terminal.
///
/// `RUST_LOG` controls the level of the log, which is `info` without it. Debug builds also log
/// the place in the code.
pub fn install() -> Result<()> {
    let is_terminal = io::stderr().is_terminal();
    let theme = if is_terminal { Theme::dark() } else { Theme::new() };
    HookBuilder::default().theme(theme).install()?;

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let layer = fmt::layer()
        .with_writer(io::stderr)
        .with_ansi(is_terminal)
        .with_file(cfg!(debug_assertions))
        .with_line_number(cfg!(debug_assertions))
        .with_target(false)
        .with_filter(filter);
    let registry = tracing_subscriber::registry().with(layer);
    #[cfg(all(debug_assertions, feature = "tokio-console"))]
    let registry = registry.with(console_subscriber::spawn());
    registry.try_init()?;
    Ok(())
}
