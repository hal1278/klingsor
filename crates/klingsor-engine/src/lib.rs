//! Runtime assembly primitives for the simulator engine.
//!
//! This crate owns runtime signal inventory, provider topology, and provider
//! execution surfaces. Output, effects, observe, CLI parsing, and end-to-end
//! run execution are outside the current implementation slice.

mod run;
mod runtime;
mod state_provider;
mod topology;

pub use run::BlockLoopState;
pub use runtime::{
    validate_runtime_signal_inventory, EngineError, RuntimeSignalEntry, RuntimeSignalId,
};
pub use state_provider::{
    ExplicitInitialStateEntry, ExplicitProviderSpec, ExplicitSignalBlockStateProvider,
    SignalBlockStateProvider, SignalBlockStateProviderSpec,
};
pub use topology::{ProviderSignalEntry, ProviderTopology};
