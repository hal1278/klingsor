use core::fmt;
use std::io;
use std::path::PathBuf;

use klingsor_engine::EngineError;
use klingsor_rinex::nav::RinexNavError;

/// Error returned by a `klingsor` command.
#[derive(Debug)]
pub enum CliError {
    /// The config file could not be read.
    ReadConfig { path: PathBuf, source: io::Error },
    /// The config file is malformed or does not match the config shape.
    ParseConfig { path: PathBuf, message: String },
    /// A config field violates a validation rule.
    InvalidField { field: String, reason: String },
    /// The RINEX Navigation source named by `navigation.rinex_nav` is unusable.
    RinexNav {
        path: PathBuf,
        source: RinexNavError,
    },
    /// The engine failed while running the scenario.
    Run(EngineError),
    /// The command result could not be written.
    Report(io::Error),
}

impl CliError {
    pub(crate) fn field(field: impl Into<String>, reason: impl fmt::Display) -> Self {
        Self::InvalidField {
            field: field.into(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadConfig { path, source } => {
                write!(f, "failed to read config {}: {source}", path.display())
            }
            Self::ParseConfig { path, message } => {
                write!(f, "invalid config {}: {message}", path.display())
            }
            Self::InvalidField { field, reason } => write!(f, "{field}: {reason}"),
            Self::RinexNav { path, source } => {
                write!(f, "navigation.rinex_nav: {}: {source}", path.display())
            }
            Self::Run(source) => write!(f, "run failed: {source}"),
            Self::Report(source) => write!(f, "failed to write the result: {source}"),
        }
    }
}

impl std::error::Error for CliError {}
