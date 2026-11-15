use std::collections::{HashMap, HashSet};

use klingsor_domain::{BlockEpoch, BlockSpec, GpstTime, SignalBlockState, SignalSpec};

use crate::runtime::{EngineError, NavigationSourceSpec, ReceiverSpec, RuntimeSignalId};
use crate::topology::ProviderTopology;

/// Declarative provider specification.
#[derive(Debug, Clone, PartialEq)]
pub enum SignalBlockStateProviderSpec {
    Explicit(ExplicitProviderSpec),
    BroadcastEphemeris(BroadcastEphemerisProviderSpec),
}

/// Declarative specification for an explicit state provider.
#[derive(Debug, Clone, PartialEq)]
pub struct ExplicitProviderSpec {
    pub states: Vec<ExplicitInitialStateEntry>,
}

impl ExplicitProviderSpec {
    /// Creates an explicit provider specification.
    #[must_use]
    pub fn new(states: Vec<ExplicitInitialStateEntry>) -> Self {
        Self { states }
    }
}

/// Explicit provider initial state entry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplicitInitialStateEntry {
    pub id: RuntimeSignalId,
    pub initial_block_state: SignalBlockState,
}

impl ExplicitInitialStateEntry {
    /// Creates an explicit initial state entry.
    #[must_use]
    pub const fn new(id: RuntimeSignalId, initial_block_state: SignalBlockState) -> Self {
        Self {
            id,
            initial_block_state,
        }
    }
}

/// Declarative specification for a broadcast-ephemeris state provider.
#[derive(Debug, Clone, PartialEq)]
pub struct BroadcastEphemerisProviderSpec {
    pub receiver: ReceiverSpec,
    pub navigation_source: NavigationSourceSpec,
}

impl BroadcastEphemerisProviderSpec {
    /// Creates a broadcast-ephemeris provider specification.
    #[must_use]
    pub const fn new(receiver: ReceiverSpec, navigation_source: NavigationSourceSpec) -> Self {
        Self {
            receiver,
            navigation_source,
        }
    }
}

/// Live object that supplies signal block states.
pub trait SignalBlockStateProvider {
    fn fill_block_states(
        &mut self,
        epoch: BlockEpoch,
        out: &mut [SignalBlockState],
    ) -> Result<(), EngineError>;
}

/// Runtime provider dispatch boundary.
#[derive(Debug, Clone)]
pub enum RuntimeSignalBlockStateProvider {
    Explicit(ExplicitSignalBlockStateProvider),
    BroadcastEphemeris(BroadcastEphemerisSignalBlockStateProvider),
}

impl SignalBlockStateProvider for RuntimeSignalBlockStateProvider {
    fn fill_block_states(
        &mut self,
        epoch: BlockEpoch,
        out: &mut [SignalBlockState],
    ) -> Result<(), EngineError> {
        match self {
            Self::Explicit(provider) => provider.fill_block_states(epoch, out),
            Self::BroadcastEphemeris(provider) => provider.fill_block_states(epoch, out),
        }
    }
}

/// Explicit signal block state provider.
#[derive(Debug, Clone)]
pub struct ExplicitSignalBlockStateProvider {
    states_by_dense_order: Vec<SignalBlockState>,
}

impl ExplicitSignalBlockStateProvider {
    /// Constructs an explicit provider and validates coverage against topology.
    pub fn new(
        topology: &ProviderTopology,
        spec: &ExplicitProviderSpec,
    ) -> Result<Self, EngineError> {
        let mut id_to_dense_index = HashMap::with_capacity(topology.signals.len());
        for (dense_index, signal) in topology.signals.iter().enumerate() {
            id_to_dense_index.insert(signal.id, dense_index);
        }

        let mut explicit_ids = HashSet::with_capacity(spec.states.len());
        let mut states_by_dense_order =
            vec![SignalBlockState::new(0.0, 0.0, 0.0, 0.0); topology.signals.len()];
        for state_entry in &spec.states {
            if !explicit_ids.insert(state_entry.id) {
                return Err(EngineError::DuplicateExplicitInitialState { id: state_entry.id });
            }

            let dense_index = id_to_dense_index
                .get(&state_entry.id)
                .copied()
                .ok_or(EngineError::ExtraExplicitInitialState { id: state_entry.id })?;
            states_by_dense_order[dense_index] = state_entry.initial_block_state;
        }

        for signal in &topology.signals {
            if !explicit_ids.contains(&signal.id) {
                return Err(EngineError::MissingExplicitInitialState { id: signal.id });
            }
        }

        Ok(Self {
            states_by_dense_order,
        })
    }

    /// Returns the number of states this provider fills.
    #[must_use]
    pub fn len(&self) -> usize {
        self.states_by_dense_order.len()
    }

    /// Returns whether this provider has no signals.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states_by_dense_order.is_empty()
    }
}

impl SignalBlockStateProvider for ExplicitSignalBlockStateProvider {
    fn fill_block_states(
        &mut self,
        _epoch: BlockEpoch,
        out: &mut [SignalBlockState],
    ) -> Result<(), EngineError> {
        let expected = self.states_by_dense_order.len();
        let actual = out.len();
        if actual != expected {
            return Err(EngineError::ProviderOutputBufferLengthMismatch { expected, actual });
        }

        out.copy_from_slice(&self.states_by_dense_order);
        Ok(())
    }
}

/// Broadcast-ephemeris signal block state provider skeleton.
#[derive(Debug, Clone)]
pub struct BroadcastEphemerisSignalBlockStateProvider {
    topology: ProviderTopology,
    spec: BroadcastEphemerisProviderSpec,
    start_time: GpstTime,
    block_spec: BlockSpec,
}

impl BroadcastEphemerisSignalBlockStateProvider {
    /// Validates construction inputs for the broadcast-ephemeris provider skeleton.
    pub fn new(
        topology: ProviderTopology,
        spec: BroadcastEphemerisProviderSpec,
        start_time: GpstTime,
        block_spec: BlockSpec,
    ) -> Result<Self, EngineError> {
        for signal in &topology.signals {
            validate_broadcast_ephemeris_signal(signal.spec)?;
        }

        let _provider = Self {
            topology,
            spec,
            start_time,
            block_spec,
        };

        Err(EngineError::BroadcastEphemerisProviderNotImplemented)
    }

    /// Returns the topology this provider skeleton was constructed with.
    #[must_use]
    pub fn topology(&self) -> &ProviderTopology {
        &self.topology
    }

    /// Returns the provider-family declarative spec.
    #[must_use]
    pub fn spec(&self) -> &BroadcastEphemerisProviderSpec {
        &self.spec
    }

    /// Returns the scenario start time.
    #[must_use]
    pub const fn start_time(&self) -> GpstTime {
        self.start_time
    }

    /// Returns the run-level block spec.
    #[must_use]
    pub const fn block_spec(&self) -> BlockSpec {
        self.block_spec
    }
}

impl SignalBlockStateProvider for BroadcastEphemerisSignalBlockStateProvider {
    fn fill_block_states(
        &mut self,
        _epoch: BlockEpoch,
        _out: &mut [SignalBlockState],
    ) -> Result<(), EngineError> {
        Err(EngineError::BroadcastEphemerisProviderNotImplemented)
    }
}

fn validate_broadcast_ephemeris_signal(_spec: SignalSpec) -> Result<(), EngineError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::RuntimeSignalEntry;
    use crate::runtime::{NavigationSourceSpec, ReceiverSpec, RinexNavSourceSpec};
    use crate::topology::ProviderTopology;
    use klingsor_domain::{
        BlockSpec, Constellation, GpstTime, SampleRateHz, SatelliteId, SignalCode, SignalSpec,
    };

    fn signal(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
            SignalCode::L1CA,
        )
    }

    fn state(amplitude: f32) -> SignalBlockState {
        SignalBlockState::new(10.0 * f64::from(amplitude), 0.0, 0.0, amplitude)
    }

    fn epoch() -> BlockEpoch {
        let block_spec = BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 16).unwrap();
        BlockEpoch::for_block(block_spec, 0).unwrap()
    }

    fn start_time() -> GpstTime {
        GpstTime::from_nanoseconds_since_epoch(123_456_789)
    }

    fn topology() -> ProviderTopology {
        let signals = [
            RuntimeSignalEntry::new(RuntimeSignalId::new(42), signal(1)),
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(2)),
        ];
        ProviderTopology::from_runtime_signals(&signals).unwrap()
    }

    #[test]
    fn broadcast_ephemeris_provider_spec_preserves_receiver_and_navigation_source_specs() {
        let receiver = ReceiverSpec::from_ecef_meters(1.0, 2.0, 3.0).unwrap();
        let navigation_source =
            NavigationSourceSpec::RinexNav(RinexNavSourceSpec::new("scenario.nav").unwrap());

        let spec = SignalBlockStateProviderSpec::BroadcastEphemeris(
            BroadcastEphemerisProviderSpec::new(receiver, navigation_source.clone()),
        );

        assert_eq!(
            spec,
            SignalBlockStateProviderSpec::BroadcastEphemeris(BroadcastEphemerisProviderSpec {
                receiver,
                navigation_source,
            })
        );
    }

    #[test]
    fn broadcast_ephemeris_provider_skeleton_reaches_not_implemented_boundary() {
        let topology = topology();
        let receiver = ReceiverSpec::from_ecef_meters(1.0, 2.0, 3.0).unwrap();
        let navigation_source =
            NavigationSourceSpec::RinexNav(RinexNavSourceSpec::new("scenario.nav").unwrap());
        let spec = BroadcastEphemerisProviderSpec::new(receiver, navigation_source);

        let result = BroadcastEphemerisSignalBlockStateProvider::new(
            topology,
            spec,
            start_time(),
            BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 16).unwrap(),
        );

        assert!(matches!(
            result,
            Err(EngineError::BroadcastEphemerisProviderNotImplemented)
        ));
    }

    #[test]
    fn explicit_signal_block_state_provider_fills_states_in_dense_order() {
        let topology = topology();
        let spec = ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(7), state(0.7)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.42)),
        ]);
        let mut provider = ExplicitSignalBlockStateProvider::new(&topology, &spec).unwrap();
        let mut out = vec![state(0.0); topology.len()];

        provider.fill_block_states(epoch(), &mut out).unwrap();

        assert_eq!(out, vec![state(0.42), state(0.7)]);
    }

    #[test]
    fn missing_explicit_initial_state_is_validation_error() {
        let topology = topology();
        let spec = ExplicitProviderSpec::new(vec![ExplicitInitialStateEntry::new(
            RuntimeSignalId::new(42),
            state(0.42),
        )]);

        let result = ExplicitSignalBlockStateProvider::new(&topology, &spec);

        assert!(matches!(
            result,
            Err(EngineError::MissingExplicitInitialState { id })
                if id == RuntimeSignalId::new(7)
        ));
    }

    #[test]
    fn extra_explicit_initial_state_is_validation_error() {
        let topology = topology();
        let spec = ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.42)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(7), state(0.7)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(100), state(1.0)),
        ]);

        let result = ExplicitSignalBlockStateProvider::new(&topology, &spec);

        assert!(matches!(
            result,
            Err(EngineError::ExtraExplicitInitialState { id })
                if id == RuntimeSignalId::new(100)
        ));
    }

    #[test]
    fn duplicate_explicit_initial_state_is_validation_error() {
        let topology = topology();
        let spec = ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.42)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.5)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(7), state(0.7)),
        ]);

        let result = ExplicitSignalBlockStateProvider::new(&topology, &spec);

        assert!(matches!(
            result,
            Err(EngineError::DuplicateExplicitInitialState { id })
                if id == RuntimeSignalId::new(42)
        ));
    }

    #[test]
    fn provider_output_buffer_length_mismatch_is_error() {
        let topology = topology();
        let spec = ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.42)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(7), state(0.7)),
        ]);
        let mut provider = ExplicitSignalBlockStateProvider::new(&topology, &spec).unwrap();
        let mut out = vec![state(0.0); 1];

        assert_eq!(
            provider.fill_block_states(epoch(), &mut out),
            Err(EngineError::ProviderOutputBufferLengthMismatch {
                expected: 2,
                actual: 1,
            })
        );
    }

    #[test]
    fn runtime_signal_id_is_not_used_as_dense_index_for_provider_output() {
        let topology = topology();
        let spec = ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(7), state(0.7)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.42)),
        ]);
        let mut provider = ExplicitSignalBlockStateProvider::new(&topology, &spec).unwrap();
        let mut out = vec![state(0.0); 2];

        provider.fill_block_states(epoch(), &mut out).unwrap();

        assert_eq!(topology.signals[0].id, RuntimeSignalId::new(42));
        assert_eq!(topology.signals[1].id, RuntimeSignalId::new(7));
        assert_eq!(out[0], state(0.42));
        assert_eq!(out[1], state(0.7));
    }
}
