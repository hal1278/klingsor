use core::fmt;
use core::num::{NonZeroU64, NonZeroUsize};

use crate::time::{GpstDuration, ATTOSECONDS_PER_SECOND};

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

    /// Converts `duration` to an exact integer sample count at this sample rate.
    pub const fn exact_sample_count(
        self,
        duration: GpstDuration,
    ) -> Result<i128, ExactSampleCountError> {
        let duration_attoseconds = duration.as_attoseconds();
        let sample_rate_i128 = self.0.get() as i128;
        let whole_seconds = duration_attoseconds / ATTOSECONDS_PER_SECOND;
        let rem_attoseconds = duration_attoseconds % ATTOSECONDS_PER_SECOND;
        let rem_scaled = rem_attoseconds * sample_rate_i128;

        if rem_scaled % ATTOSECONDS_PER_SECOND != 0 {
            return Err(ExactSampleCountError::NotIntegerSampleCount);
        }

        let rem_samples = rem_scaled / ATTOSECONDS_PER_SECOND;
        match whole_seconds.checked_mul(sample_rate_i128) {
            Some(whole_samples) => match whole_samples.checked_add(rem_samples) {
                Some(total) => Ok(total),
                None => Err(ExactSampleCountError::Overflow),
            },
            None => Err(ExactSampleCountError::Overflow),
        }
    }

    /// Returns the duration of `sample_count` samples, rounded to the nearest attosecond.
    ///
    /// The rounding applies to the total, so it does not accumulate with the count.
    #[must_use]
    pub const fn duration_of_samples(self, sample_count: u64) -> GpstDuration {
        let sample_rate = self.0.get() as i128;
        let sample_count = sample_count as i128;
        let whole_seconds = sample_count / sample_rate;
        let rem_scaled = (sample_count % sample_rate) * ATTOSECONDS_PER_SECOND;

        GpstDuration::from_attoseconds(
            whole_seconds * ATTOSECONDS_PER_SECOND + (rem_scaled + sample_rate / 2) / sample_rate,
        )
    }
}

/// Error returned when converting a [`GpstDuration`] to an exact integer sample count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactSampleCountError {
    /// Duration is not an exact integer multiple of one sample period.
    NotIntegerSampleCount,
    /// Exact sample count overflows `i128`.
    Overflow,
}

impl fmt::Display for ExactSampleCountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotIntegerSampleCount => {
                f.write_str("duration is not representable as an integer sample count")
            }
            Self::Overflow => f.write_str("exact sample count overflows i128"),
        }
    }
}

impl std::error::Error for ExactSampleCountError {}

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
    fn sample_rate_hz_exact_sample_count_handles_integer_fractional_and_overflow() {
        let fs = SampleRateHz::new(4).unwrap();
        assert_eq!(fs.exact_sample_count(GpstDuration::ZERO), Ok(0));
        assert_eq!(
            fs.exact_sample_count(GpstDuration::from_milliseconds(250)),
            Ok(1)
        );
        assert_eq!(
            fs.exact_sample_count(GpstDuration::from_milliseconds(-1_250)),
            Ok(-5)
        );
        assert_eq!(
            fs.exact_sample_count(GpstDuration::from_milliseconds(125)),
            Err(ExactSampleCountError::NotIntegerSampleCount)
        );

        let max_fs = SampleRateHz::new(u64::MAX).unwrap();
        let max_whole_seconds_duration = GpstDuration::from_attoseconds(
            (i128::MAX / ATTOSECONDS_PER_SECOND) * ATTOSECONDS_PER_SECOND,
        );
        assert_eq!(
            max_fs.exact_sample_count(max_whole_seconds_duration),
            Err(ExactSampleCountError::Overflow)
        );
    }

    #[test]
    fn sample_rate_hz_exact_sample_count_handles_sub_nanosecond_durations() {
        let one_ghz = SampleRateHz::new(1_000_000_000).unwrap();
        let two_ghz = SampleRateHz::new(2_000_000_000).unwrap();
        let ten_ghz = SampleRateHz::new(10_000_000_000).unwrap();

        // 0.5 ns = 500_000_000 as.
        let half_ns = GpstDuration::from_attoseconds(500_000_000);
        assert_eq!(two_ghz.exact_sample_count(half_ns), Ok(1));
        assert_eq!(two_ghz.exact_sample_count(-half_ns), Ok(-1));
        assert_eq!(
            one_ghz.exact_sample_count(half_ns),
            Err(ExactSampleCountError::NotIntegerSampleCount)
        );
        assert_eq!(
            one_ghz.exact_sample_count(-half_ns),
            Err(ExactSampleCountError::NotIntegerSampleCount)
        );

        // 0.1 ns = 100_000_000 as.
        let tenth_ns = GpstDuration::from_attoseconds(100_000_000);
        assert_eq!(ten_ghz.exact_sample_count(tenth_ns), Ok(1));
        assert_eq!(ten_ghz.exact_sample_count(-tenth_ns), Ok(-1));
        assert_eq!(
            two_ghz.exact_sample_count(tenth_ns),
            Err(ExactSampleCountError::NotIntegerSampleCount)
        );
        assert_eq!(
            two_ghz.exact_sample_count(-tenth_ns),
            Err(ExactSampleCountError::NotIntegerSampleCount)
        );

        // Whole seconds plus a sub-nanosecond remainder of the same sign.
        let one_s_plus_half_ns =
            GpstDuration::from_seconds(1) + GpstDuration::from_attoseconds(500_000_000);
        assert_eq!(
            two_ghz.exact_sample_count(one_s_plus_half_ns),
            Ok(2_000_000_001)
        );
        assert_eq!(
            two_ghz.exact_sample_count(-one_s_plus_half_ns),
            Ok(-2_000_000_001)
        );
    }

    #[test]
    fn duration_of_samples_rounds_the_total_to_the_nearest_attosecond() {
        let fs = SampleRateHz::new(16_368_000).unwrap();
        let attoseconds = |count| fs.duration_of_samples(count).as_attoseconds();
        assert_eq!(attoseconds(0), 0);
        assert_eq!(attoseconds(1), 61_094_819_159);
        assert_eq!(attoseconds(2), 122_189_638_319);
        assert_eq!(attoseconds(1_000), 61_094_819_159_335);
        assert_eq!(attoseconds(16_368_000), ATTOSECONDS_PER_SECOND);
        assert_eq!(
            attoseconds(16_368_000 * 604_800 + 16_368),
            GpstDuration::from_milliseconds(604_800_001).as_attoseconds()
        );

        let max = SampleRateHz::new(u64::MAX).unwrap();
        assert_eq!(
            max.duration_of_samples(u64::MAX),
            GpstDuration::from_seconds(1)
        );
        let one_hz = SampleRateHz::new(1).unwrap();
        assert_eq!(
            one_hz.duration_of_samples(u64::MAX).as_attoseconds(),
            i128::from(u64::MAX) * ATTOSECONDS_PER_SECOND
        );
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
