//! Command-line front end of the simulator.
//!
//! This crate owns CLI parsing, config loading and validation, external
//! navigation file loading, normalization into a `RuntimeScenario`, and engine
//! startup. It does not own the block loop, providers, synthesis, or output.

use std::io::Write;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

pub mod config;
mod describe;
mod error;
mod normalize;
mod time;

pub use error::CliError;
pub use normalize::{load_scenario, LoadedScenario};

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(name = "klingsor", version, about = "GNSS IQ signal simulator")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check a config file without producing output.
    Validate { config: PathBuf },
    /// Print the normalized scenario of a config file.
    Describe { config: PathBuf },
    /// Run the scenario of a config file.
    Run { config: PathBuf },
}

/// Executes one command, writing results to `out` and warnings to `diagnostics`.
pub fn execute(
    cli: &Cli,
    out: &mut impl Write,
    diagnostics: &mut impl Write,
) -> Result<(), CliError> {
    let (Command::Validate { config } | Command::Describe { config } | Command::Run { config }) =
        &cli.command;
    let loaded = load_scenario(config)?;
    for warning in &loaded.warnings {
        writeln!(diagnostics, "warning: {warning}").map_err(CliError::Report)?;
    }

    let report = match cli.command {
        Command::Validate { .. } => format!("{}: valid\n", config.display()),
        Command::Describe { .. } => describe::describe(&loaded.scenario),
        Command::Run { .. } => {
            let summary = klingsor_engine::run_scenario(&loaded.scenario).map_err(CliError::Run)?;
            for warning in &summary.warnings {
                writeln!(diagnostics, "warning: {warning}").map_err(CliError::Report)?;
            }
            format!(
                "blocks: {}\nsaturated_components: {}\n",
                summary.block_count, summary.saturated_component_count
            )
        }
    };
    out.write_all(report.as_bytes()).map_err(CliError::Report)
}
