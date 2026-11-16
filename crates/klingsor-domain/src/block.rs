use core::fmt;
use core::num::{NonZeroU64, NonZeroUsize};

/// Integer sample rate in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SampleRateHz(NonZeroU64);

impl SampleRateHz {
    /// Creates a sample rate, rejecting zero.
    pub const fn new(hz: u64) -> Result<Self, SampleRateHzError> {
        match NonZeroU64::new(hz) {
            Some(hz) => Ok(Self(hz)),
            None => Err(SampleRateHzError::Zero),
        }
    }

    /// Returns the sample rate in Hz.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// Error returned when constructing [`SampleRateHz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleRateHzError {
    /// Sample rate must be non-zero.
    Zero,
}

impl fmt::Display for SampleRateHzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zero => f.write_str("sample rate must be non-zero"),
        }
    }
}

impl std::error::Error for SampleRateHzError {}

/// Run-level discrete sample grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockSpec {
    sample_rate_hz: SampleRateHz,
    block_samples: NonZeroUsize,
}

impl BlockSpec {
    /// Creates a block specification, rejecting zero block sample counts.
    pub const fn new(
        sample_rate_hz: SampleRateHz,
        block_samples: usize,
    ) -> Result<Self, BlockSpecError> {
        match NonZeroUsize::new(block_samples) {
            Some(block_samples) => Ok(Self {
                sample_rate_hz,
                block_samples,
            }),
            None => Err(BlockSpecError::ZeroBlockSamples),
        }
    }

    /// Returns the sample rate.
    #[must_use]
    pub const fn sample_rate_hz(self) -> SampleRateHz {
        self.sample_rate_hz
    }

    /// Returns the number of samples in each block.
    #[must_use]
    pub const fn block_samples(self) -> usize {
        self.block_samples.get()
    }
}

/// Error returned when constructing [`BlockSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockSpecError {
    /// Block sample count must be non-zero.
    ZeroBlockSamples,
}

impl fmt::Display for BlockSpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroBlockSamples => f.write_str("block sample count must be non-zero"),
        }
    }
}

impl std::error::Error for BlockSpecError {}

/// Position of a block in the block sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockEpoch {
    block_index: u64,
    first_sample_index: u64,
}

impl BlockEpoch {
    /// Creates a block epoch by deriving `first_sample_index` from `block_index`.
    pub fn for_block(block_spec: BlockSpec, block_index: u64) -> Result<Self, BlockEpochError> {
        let first_sample_index = block_first_sample_index(block_spec, block_index)?;
        Ok(Self {
            block_index,
            first_sample_index,
        })
    }

    /// Returns the block index.
    #[must_use]
    pub const fn block_index(self) -> u64 {
        self.block_index
    }

    /// Returns the absolute index of the first sample in the block.
    #[must_use]
    pub const fn first_sample_index(self) -> u64 {
        self.first_sample_index
    }
}

fn block_first_sample_index(
    block_spec: BlockSpec,
    block_index: u64,
) -> Result<u64, BlockEpochError> {
    let block_samples = u64::try_from(block_spec.block_samples())
        .map_err(|_| BlockEpochError::BlockSamplesOutOfRange)?;

    block_index
        .checked_mul(block_samples)
        .ok_or(BlockEpochError::FirstSampleIndexOverflow)
}

/// Error returned when constructing [`BlockEpoch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEpochError {
    /// `block_samples` cannot be represented as `u64`.
    BlockSamplesOutOfRange,
    /// `block_index * block_samples` overflowed `u64`.
    FirstSampleIndexOverflow,
}

impl fmt::Display for BlockEpochError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlockSamplesOutOfRange => {
                f.write_str("block sample count cannot be represented as u64")
            }
            Self::FirstSampleIndexOverflow => f.write_str("first sample index overflows u64"),
        }
    }
}

impl std::error::Error for BlockEpochError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_rate_hz_rejects_zero() {
        assert_eq!(SampleRateHz::new(0), Err(SampleRateHzError::Zero));
    }

    #[test]
    fn block_spec_rejects_zero_block_samples() {
        let sample_rate_hz = SampleRateHz::new(16_368_000).unwrap();

        assert_eq!(
            BlockSpec::new(sample_rate_hz, 0),
            Err(BlockSpecError::ZeroBlockSamples)
        );
    }

    #[test]
    fn block_epoch_first_sample_index_matches_block_index_times_block_samples() {
        let sample_rate_hz = SampleRateHz::new(16_368_000).unwrap();
        let block_spec = BlockSpec::new(sample_rate_hz, 1024).unwrap();

        let epoch = BlockEpoch::for_block(block_spec, 7).unwrap();

        assert_eq!(epoch.block_index(), 7);
        assert_eq!(epoch.first_sample_index(), 7 * 1024);
    }

    #[test]
    fn block_epoch_rejects_first_sample_index_overflow() {
        let sample_rate_hz = SampleRateHz::new(16_368_000).unwrap();
        let block_spec = BlockSpec::new(sample_rate_hz, 1024).unwrap();

        assert_eq!(
            BlockEpoch::for_block(block_spec, u64::MAX),
            Err(BlockEpochError::FirstSampleIndexOverflow)
        );
    }
}
