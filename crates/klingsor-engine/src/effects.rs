use core::f64::consts::TAU;

use num_complex::Complex32;
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::runtime::EngineError;

/// ChaCha 32-bit words consumed by one complex noise sample.
const WORDS_PER_SAMPLE: u128 = 2;

/// Additive white Gaussian noise parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AwgnSpec {
    /// Standard deviation of each of the I and Q components, in full-scale units.
    pub sigma: f32,
    /// Seed that, with the absolute sample index, determines every noise value.
    pub seed: u64,
}

/// Validated effects applied to the composite block before the output codec.
///
/// Each sample becomes `gain * sample + noise`; `sigma` is not scaled by `gain`.
/// The default applies no effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectsSpec {
    gain: f32,
    awgn: Option<AwgnSpec>,
}

impl EffectsSpec {
    /// Creates an effects specification from a linear amplitude gain and optional AWGN.
    ///
    /// `gain` and `sigma` must be finite and non-negative.
    pub fn new(gain: f32, awgn: Option<AwgnSpec>) -> Result<Self, EngineError> {
        if !(gain.is_finite() && gain >= 0.0) {
            return Err(EngineError::InvalidEffectGain { gain });
        }
        if let Some(AwgnSpec { sigma, .. }) = awgn {
            if !(sigma.is_finite() && sigma >= 0.0) {
                return Err(EngineError::InvalidAwgnSigma { sigma });
            }
        }

        Ok(Self { gain, awgn })
    }

    /// Returns the linear amplitude gain.
    #[must_use]
    pub const fn gain(self) -> f32 {
        self.gain
    }

    /// Returns the AWGN parameters, if AWGN is enabled.
    #[must_use]
    pub const fn awgn(self) -> Option<AwgnSpec> {
        self.awgn
    }
}

impl Default for EffectsSpec {
    fn default() -> Self {
        Self {
            gain: 1.0,
            awgn: None,
        }
    }
}

/// Live effects applied in the block loop.
#[derive(Debug, Clone)]
pub(crate) struct Effects {
    gain: f32,
    awgn: Option<Awgn>,
}

impl Effects {
    pub(crate) fn new(spec: EffectsSpec) -> Self {
        Self {
            gain: spec.gain,
            // A zero sigma is skipped so that samples stay bit-identical.
            awgn: spec.awgn.filter(|awgn| awgn.sigma > 0.0).map(Awgn::new),
        }
    }

    /// Applies the effects to consecutive samples starting at `first_sample_index`.
    pub(crate) fn apply(&mut self, first_sample_index: u64, samples: &mut [Complex32]) {
        if self.gain != 1.0 {
            for sample in samples.iter_mut() {
                *sample *= self.gain;
            }
        }
        if let Some(awgn) = &mut self.awgn {
            awgn.add(first_sample_index, samples);
        }
    }
}

/// Counter-based Gaussian noise.
///
/// Sample `n` takes words `2n` and `2n + 1` of the ChaCha8 keystream whose key is the
/// little-endian seed followed by zeros, and maps them with the Box-Muller transform.
/// Every sample consumes the same number of words, so any sample is reachable by seeking.
#[derive(Debug, Clone)]
struct Awgn {
    sigma: f64,
    rng: ChaCha8Rng,
}

impl Awgn {
    fn new(spec: AwgnSpec) -> Self {
        let mut key = [0; 32];
        key[..8].copy_from_slice(&spec.seed.to_le_bytes());

        Self {
            sigma: f64::from(spec.sigma),
            rng: ChaCha8Rng::from_seed(key),
        }
    }

    fn add(&mut self, first_sample_index: u64, samples: &mut [Complex32]) {
        /// 2^-32.
        const UNIT: f64 = 1.0 / 4_294_967_296.0;

        self.rng
            .set_word_pos(u128::from(first_sample_index) * WORDS_PER_SAMPLE);
        for sample in samples {
            let words = self.rng.next_u64();
            // (0, 1], so that the logarithm is finite.
            let radius_uniform = (f64::from(words as u32) + 1.0) * UNIT;
            let angle_uniform = f64::from((words >> 32) as u32) * UNIT;
            let radius = self.sigma * (-2.0 * radius_uniform.ln()).sqrt();
            let (sin, cos) = (TAU * angle_uniform).sin_cos();
            *sample += Complex32::new((radius * cos) as f32, (radius * sin) as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGMA: f32 = 0.25;

    fn awgn_effects(seed: u64) -> Effects {
        let awgn = AwgnSpec { sigma: SIGMA, seed };
        Effects::new(EffectsSpec::new(1.0, Some(awgn)).unwrap())
    }

    fn noise(effects: &mut Effects, first_sample_index: u64, len: usize) -> Vec<Complex32> {
        let mut samples = vec![Complex32::new(0.0, 0.0); len];
        effects.apply(first_sample_index, &mut samples);
        samples
    }

    /// Expected values from a separate ChaCha8 and Box-Muller implementation in Python,
    /// whose keystream reproduces the published all-zero-key ChaCha8 test vector.
    #[test]
    fn noise_matches_independently_computed_values() {
        let expected = [
            (0, -0.174_503_73, -0.131_439_8),
            (1, 0.350_118_34, -0.138_029_05),
            (31, 0.039_011_13, 0.399_191_32),
            (32, -0.274_806_26, 0.008_131_081),
            (1_000_000_007, -0.238_999_44, 0.004_672_478_4),
        ];
        let mut effects = awgn_effects(12345);

        for (index, re, im) in expected {
            let actual = noise(&mut effects, index, 1)[0];
            // Tolerates a last-place difference between platform math libraries.
            assert!((actual.re - re).abs() < 1.0e-7, "I at {index}: {actual}");
            assert!((actual.im - im).abs() < 1.0e-7, "Q at {index}: {actual}");
        }
    }

    #[test]
    fn noise_does_not_depend_on_how_the_samples_are_partitioned() {
        let whole = noise(&mut awgn_effects(7), 0, 1000);

        // Chunk lengths that start inside, at, and across ChaCha output buffers.
        for chunk_len in [1, 7, 31, 32, 33, 500] {
            let mut effects = awgn_effects(7);
            let chunked: Vec<_> = (0..whole.len())
                .step_by(chunk_len)
                .flat_map(|start| {
                    noise(
                        &mut effects,
                        start as u64,
                        chunk_len.min(whole.len() - start),
                    )
                })
                .collect();
            assert_eq!(chunked, whole, "chunk length {chunk_len}");
        }

        // Access out of order, including backwards.
        let mut effects = awgn_effects(7);
        for start in [900, 3, 500, 0] {
            assert_eq!(
                noise(&mut effects, start as u64, 50),
                whole[start..start + 50]
            );
        }
    }

    #[test]
    fn noise_is_determined_by_the_seed() {
        let first = noise(&mut awgn_effects(1), 0, 256);

        assert_eq!(noise(&mut awgn_effects(1), 0, 256), first);
        let other = noise(&mut awgn_effects(2), 0, 256);
        assert!(first.iter().zip(&other).all(|(a, b)| a != b));
    }

    /// Every limit is five standard errors of the estimator for ideal Gaussian noise.
    #[test]
    fn noise_is_white_gaussian_with_independent_components() {
        const N: usize = 1 << 20;
        let n = N as f64;
        let samples = noise(&mut awgn_effects(12345), 0, N);
        let unit = |v: f32| f64::from(v) / f64::from(SIGMA);
        let i: Vec<f64> = samples.iter().map(|s| unit(s.re)).collect();
        let q: Vec<f64> = samples.iter().map(|s| unit(s.im)).collect();
        let mean_of =
            |f: &dyn Fn(usize) -> f64, len: usize| (0..len).map(f).sum::<f64>() / len as f64;
        let assert_near = |name: &str, actual: f64, expected: f64, standard_error: f64| {
            assert!(
                (actual - expected).abs() < 5.0 * standard_error,
                "{name}: {actual}, expected {expected}"
            );
        };

        for (name, x) in [("I", &i), ("Q", &q)] {
            let moment = |k: i32| mean_of(&|j| x[j].powi(k), N);
            assert_near(name, moment(1), 0.0, (1.0 / n).sqrt());
            assert_near(name, moment(2), 1.0, (2.0 / n).sqrt());
            assert_near(name, moment(3), 0.0, (15.0 / n).sqrt());
            assert_near(name, moment(4), 3.0, (96.0 / n).sqrt());

            // Two-sided probabilities of the standard normal distribution.
            for (limit, p) in [
                (1.0, 0.682_689_492),
                (2.0, 0.954_499_736),
                (3.0, 0.997_300_204),
            ] {
                let inside = mean_of(&|j| f64::from(u8::from(x[j].abs() < limit)), N);
                assert_near(name, inside, p, (p * (1.0 - p) / n).sqrt());
            }

            let lag_one = mean_of(&|j| x[j] * x[j + 1], N - 1);
            assert_near(name, lag_one, 0.0, (1.0 / n).sqrt());
        }

        assert_near("I*Q", mean_of(&|j| i[j] * q[j], N), 0.0, (1.0 / n).sqrt());
        // Independence also requires uncorrelated powers: Var(I^2 Q^2) = 9 - 1.
        let power = mean_of(&|j| (i[j] * q[j]).powi(2), N);
        assert_near("I^2*Q^2", power, 1.0, (8.0 / n).sqrt());
    }

    #[test]
    fn gain_scales_the_signal_but_not_the_noise() {
        let signal = Complex32::new(0.5, -0.25);
        let awgn = AwgnSpec {
            sigma: SIGMA,
            seed: 3,
        };
        let mut effects = Effects::new(EffectsSpec::new(2.0, Some(awgn)).unwrap());
        let mut samples = vec![signal; 64];

        effects.apply(0, &mut samples);

        let expected: Vec<_> = noise(&mut awgn_effects(3), 0, 64)
            .into_iter()
            .map(|noise| signal * 2.0 + noise)
            .collect();
        assert_eq!(samples, expected);
    }

    #[test]
    fn specs_without_an_effect_leave_samples_bit_identical() {
        let zero_sigma = AwgnSpec {
            sigma: 0.0,
            seed: 1,
        };
        let samples = [Complex32::new(-0.0, 0.1), Complex32::new(f32::MIN, -0.0)];
        let bits = |s: &[Complex32]| -> Vec<_> {
            s.iter().map(|s| (s.re.to_bits(), s.im.to_bits())).collect()
        };

        for spec in [
            EffectsSpec::default(),
            EffectsSpec::new(1.0, Some(zero_sigma)).unwrap(),
        ] {
            let mut actual = samples;
            Effects::new(spec).apply(0, &mut actual);
            assert_eq!(bits(&actual), bits(&samples));
        }
    }

    #[test]
    fn invalid_gain_and_sigma_are_rejected() {
        for value in [-1.0, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                EffectsSpec::new(value, None),
                Err(EngineError::InvalidEffectGain { .. })
            ));
            let awgn = AwgnSpec {
                sigma: value,
                seed: 0,
            };
            assert!(matches!(
                EffectsSpec::new(1.0, Some(awgn)),
                Err(EngineError::InvalidAwgnSigma { .. })
            ));
        }
    }
}
