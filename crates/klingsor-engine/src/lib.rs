//! Runtime assembly primitives for the simulator engine.
//!
//! This crate owns runtime signal inventory, provider topology, provider
//! execution surfaces, the block loop, gain and AWGN effects, and file output.
//! Observe and TCP output are outside the current implementation slice.

mod effects;
mod output;
mod run;
mod runtime;
mod state_provider;
mod topology;

pub use effects::{AwgnSpec, EffectsSpec};
pub use output::{tag_path, OutputCodecSpec, OutputSpec, PacketizationSpec, TransportSpec};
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
