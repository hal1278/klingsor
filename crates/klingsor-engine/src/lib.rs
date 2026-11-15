//! Runtime assembly primitives for the simulator engine.
//!
//! This crate owns runtime signal inventory, provider topology, provider
//! execution surfaces, and declarative output specifications. Effects,
//! observe, CLI parsing, and end-to-end run execution are outside the current
//! implementation slice.

mod output;
mod run;
mod runtime;
mod state_provider;
mod topology;

pub use output::{
    OutputCodecSpec, OutputRunnerState, OutputSpec, PacketizationSpec, TransportSpec,
};
pub use run::BlockLoopState;
pub use runtime::{
    validate_runtime_signal_inventory, EngineError, NavigationDataSpec, NavigationSourceSpec,
    ReceiverSpec, RinexNavSourceSpec, RuntimeScenario, RuntimeSignalEntry, RuntimeSignalId,
};
pub use state_provider::{
    BroadcastEphemerisProviderSpec, BroadcastEphemerisSignalBlockStateProvider,
    ExplicitInitialStateEntry, ExplicitProviderSpec, ExplicitSignalBlockStateProvider,
    RuntimeSignalBlockStateProvider, SignalBlockStateProvider, SignalBlockStateProviderSpec,
};
pub use topology::{ProviderSignalEntry, ProviderTopology};
