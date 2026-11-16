use klingsor_domain::SignalSpec;

use crate::runtime::{
    validate_runtime_signal_inventory, EngineError, RuntimeScenario, RuntimeSignalEntry,
    RuntimeSignalId,
};

/// Provider-facing signal entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProviderSignalEntry {
    pub id: RuntimeSignalId,
    pub spec: SignalSpec,
}

impl ProviderSignalEntry {
    /// Creates a provider signal entry.
    #[must_use]
    pub const fn new(id: RuntimeSignalId, spec: SignalSpec) -> Self {
        Self { id, spec }
    }
}

/// Provider construction topology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderTopology {
    pub signals: Vec<ProviderSignalEntry>,
}

impl ProviderTopology {
    /// Builds provider topology from an unvalidated runtime signal inventory.
    pub fn from_runtime_signals(signals: &[RuntimeSignalEntry]) -> Result<Self, EngineError> {
        validate_runtime_signal_inventory(signals)?;
        Ok(Self::from_validated_signals(signals))
    }

    /// Builds provider topology from a runtime scenario, whose inventory was
    /// validated at scenario construction.
    #[must_use]
    pub fn from_runtime_scenario(scenario: &RuntimeScenario) -> Self {
        Self::from_validated_signals(scenario.signals())
    }

    fn from_validated_signals(signals: &[RuntimeSignalEntry]) -> Self {
        Self {
            signals: signals
                .iter()
                .map(|signal| ProviderSignalEntry::new(signal.id, signal.spec))
                .collect(),
        }
    }

    /// Returns the number of provider signals.
    #[must_use]
    pub fn len(&self) -> usize {
        self.signals.len()
    }

    /// Returns whether the topology is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::{Constellation, SatelliteId, SignalCode, SignalSpec};

    fn signal(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
            SignalCode::L1CA,
        )
    }

    #[test]
    fn provider_topology_preserves_runtime_signal_inventory_order() {
        let signals = [
            RuntimeSignalEntry::new(RuntimeSignalId::new(42), signal(3)),
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(1)),
            RuntimeSignalEntry::new(RuntimeSignalId::new(100), signal(2)),
        ];

        let topology = ProviderTopology::from_runtime_signals(&signals).unwrap();

        assert_eq!(
            topology.signals,
            vec![
                ProviderSignalEntry::new(RuntimeSignalId::new(42), signal(3)),
                ProviderSignalEntry::new(RuntimeSignalId::new(7), signal(1)),
                ProviderSignalEntry::new(RuntimeSignalId::new(100), signal(2)),
            ]
        );
    }
}
