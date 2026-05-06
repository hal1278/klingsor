use core::num::NonZeroUsize;

use klingsor_domain::BlockSpec;

use crate::runtime::EngineError;

/// Declarative output packetization specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PacketizationSpec {
    packet_samples: NonZeroUsize,
}

impl PacketizationSpec {
    /// Creates a packetization spec and validates it against the block grid.
    pub fn new(block_spec: BlockSpec, packet_samples: usize) -> Result<Self, EngineError> {
        let packet_samples =
            NonZeroUsize::new(packet_samples).ok_or(EngineError::ZeroPacketSamples)?;
        let block_samples = block_spec.block_samples();

        if packet_samples.get() % block_samples != 0 {
            return Err(EngineError::PacketSamplesNotBlockMultiple {
                packet_samples: packet_samples.get(),
                block_samples,
            });
        }

        Ok(Self { packet_samples })
    }

    /// Returns the number of samples in each output packet.
    #[must_use]
    pub const fn packet_samples(self) -> usize {
        self.packet_samples.get()
    }
}

#[cfg(test)]
mod tests {
    use klingsor_domain::{BlockSpec, SampleRateHz};

    use super::*;

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 1023).unwrap()
    }

    #[test]
    fn zero_packet_samples_are_rejected() {
        assert_eq!(
            PacketizationSpec::new(block_spec(), 0),
            Err(EngineError::ZeroPacketSamples)
        );
    }

    #[test]
    fn packet_samples_not_divisible_by_block_samples_are_rejected() {
        assert_eq!(
            PacketizationSpec::new(block_spec(), 1024),
            Err(EngineError::PacketSamplesNotBlockMultiple {
                packet_samples: 1024,
                block_samples: 1023,
            })
        );
    }

    #[test]
    fn one_block_packetization_is_accepted() {
        let spec = PacketizationSpec::new(block_spec(), 1023).unwrap();

        assert_eq!(spec.packet_samples(), 1023);
    }

    #[test]
    fn multiple_block_packetization_is_accepted() {
        let spec = PacketizationSpec::new(block_spec(), 4092).unwrap();

        assert_eq!(spec.packet_samples(), 4092);
    }
}
