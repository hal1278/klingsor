use core::fmt;
use std::collections::HashSet;

use klingsor_domain::{BlockEpochError, SignalSpec};
use klingsor_waveform::WaveformSynthesisError;

/// Semantic signal identifier that is stable within one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeSignalId(u32);

impl RuntimeSignalId {
    /// Creates a runtime signal identifier.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the raw identifier value.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Runtime signal inventory entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuntimeSignalEntry {
    pub id: RuntimeSignalId,
    pub spec: SignalSpec,
}

impl RuntimeSignalEntry {
    /// Creates a runtime signal inventory entry.
    #[must_use]
    pub const fn new(id: RuntimeSignalId, spec: SignalSpec) -> Self {
        Self { id, spec }
    }
}

/// Validates runtime signal inventory invariants.
pub fn validate_runtime_signal_inventory(
    signals: &[RuntimeSignalEntry],
) -> Result<(), EngineError> {
    let mut ids = HashSet::with_capacity(signals.len());
    let mut specs = HashSet::with_capacity(signals.len());

    for signal in signals {
        if !ids.insert(signal.id) {
            return Err(EngineError::DuplicateRuntimeSignalId { id: signal.id });
        }
        if !specs.insert(signal.spec) {
            return Err(EngineError::DuplicateSignalSpec { spec: signal.spec });
        }
    }

    Ok(())
}

/// Error returned by `klingsor-engine` runtime and provider construction.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    /// Runtime signal inventory contains a duplicate runtime signal id.
    DuplicateRuntimeSignalId { id: RuntimeSignalId },
    /// Runtime signal inventory contains a duplicate static signal identity.
    DuplicateSignalSpec { spec: SignalSpec },
    /// Explicit provider spec contains duplicate initial state for one id.
    DuplicateExplicitInitialState { id: RuntimeSignalId },
    /// Explicit provider spec is missing state for a topology signal id.
    MissingExplicitInitialState { id: RuntimeSignalId },
    /// Explicit provider spec references an id that is not in the topology.
    ExtraExplicitInitialState { id: RuntimeSignalId },
    /// Provider output buffer length must match provider topology length.
    ProviderOutputBufferLengthMismatch { expected: usize, actual: usize },
    /// Composite output buffer length must match `BlockSpec.block_samples()`.
    CompositeOutputBufferLengthMismatch { expected: usize, actual: usize },
    /// Packet sample count must be non-zero.
    ZeroPacketSamples,
    /// Packet sample count must be a positive integer multiple of block samples.
    PacketSamplesNotBlockMultiple {
        packet_samples: usize,
        block_samples: usize,
    },
    /// Block epoch construction failed.
    BlockEpoch { source: BlockEpochError },
    /// Waveform synthesis failed.
    WaveformSynthesis { source: WaveformSynthesisError },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateRuntimeSignalId { id } => {
                write!(f, "duplicate runtime signal id: {}", id.get())
            }
            Self::DuplicateSignalSpec { spec } => {
                write!(f, "duplicate signal spec: {spec:?}")
            }
            Self::DuplicateExplicitInitialState { id } => {
                write!(f, "duplicate explicit initial state for id {}", id.get())
            }
            Self::MissingExplicitInitialState { id } => {
                write!(f, "missing explicit initial state for id {}", id.get())
            }
            Self::ExtraExplicitInitialState { id } => {
                write!(f, "extra explicit initial state for id {}", id.get())
            }
            Self::ProviderOutputBufferLengthMismatch { expected, actual } => write!(
                f,
                "provider output buffer length mismatch: expected {expected}, got {actual}"
            ),
            Self::CompositeOutputBufferLengthMismatch { expected, actual } => write!(
                f,
                "composite output buffer length mismatch: expected {expected}, got {actual}"
            ),
            Self::ZeroPacketSamples => f.write_str("packet sample count must be non-zero"),
            Self::PacketSamplesNotBlockMultiple {
                packet_samples,
                block_samples,
            } => write!(
                f,
                "packet sample count must be a multiple of block samples: packet_samples={packet_samples}, block_samples={block_samples}"
            ),
            Self::BlockEpoch { source } => {
                write!(f, "block epoch construction failed: {source}")
            }
            Self::WaveformSynthesis { source } => {
                write!(f, "waveform synthesis failed: {source}")
            }
        }
    }
}

impl std::error::Error for EngineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::BlockEpoch { source } => Some(source),
            Self::WaveformSynthesis { source } => Some(source),
            _ => None,
        }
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
    fn duplicate_runtime_signal_id_is_validation_error() {
        let signals = [
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(1)),
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(2)),
        ];

        assert_eq!(
            validate_runtime_signal_inventory(&signals),
            Err(EngineError::DuplicateRuntimeSignalId {
                id: RuntimeSignalId::new(7),
            })
        );
    }

    #[test]
    fn duplicate_signal_spec_is_validation_error() {
        let duplicate_spec = signal(1);
        let signals = [
            RuntimeSignalEntry::new(RuntimeSignalId::new(1), duplicate_spec),
            RuntimeSignalEntry::new(RuntimeSignalId::new(2), duplicate_spec),
        ];

        assert_eq!(
            validate_runtime_signal_inventory(&signals),
            Err(EngineError::DuplicateSignalSpec {
                spec: duplicate_spec,
            })
        );
    }
}
