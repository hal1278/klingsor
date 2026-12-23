//! Shared domain value types for the simulator.
//!
//! This crate owns static signal identity, block/time values, and generic
//! signal block state. It does not own waveform synthesis, runtime assembly,
//! provider implementations, output, or CLI configuration.

mod block;
mod rf_channel;
mod signal;
mod time;

pub use block::{
    BlockEpoch, BlockEpochError, BlockSpec, BlockSpecError, ExactSampleCountError, SampleRateHz,
    SampleRateHzError,
};
pub use rf_channel::{RfChannelSpec, RfChannelSpecError};
pub use signal::{Constellation, SatelliteId, SignalBlockState, SignalCode, SignalSpec};
pub use time::{
    GpstCalendarTime, GpstDuration, GpstDurationError, GpstTime, GpstTimeConversionError,
    ATTOSECONDS_PER_SECOND, SECONDS_PER_WEEK,
};
