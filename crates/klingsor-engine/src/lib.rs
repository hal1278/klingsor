//! Runtime assembly primitives for the simulator engine.
//!
//! This crate owns runtime signal inventory, provider topology, provider
//! execution surfaces, the block loop, and file output. Effects, observe, and
//! TCP output are outside the current implementation slice.

mod output;
mod run;
mod runtime;
mod state_provider;
mod topology;

pub use output::{OutputCodecSpec, OutputSpec, PacketizationSpec, TransportSpec};
pub use run::{run_scenario, BlockLoopState, RunSummary};
pub use runtime::{
    EngineError, NavigationMessageSpec, ReceiverSpec, RuntimeScenario, RuntimeSignalEntry,
    RuntimeSignalId,
};
pub use state_provider::{
    BroadcastEphemerisProviderSpec, BroadcastEphemerisSignalBlockStateProvider,
    BroadcastEphemerisWarning, ExplicitInitialStateEntry, ExplicitProviderSpec,
    ExplicitSignalBlockStateProvider, RuntimeSignalBlockStateProvider, SignalBlockStateProvider,
    SignalBlockStateProviderSpec,
};
pub use topology::{ProviderSignalEntry, ProviderTopology};
