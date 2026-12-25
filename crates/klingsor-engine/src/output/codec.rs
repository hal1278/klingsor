use num_complex::Complex32;

use crate::runtime::EngineError;

/// Declarative output codec specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputCodecSpec {
    /// PocketSDR `INT8X2` compatibility profile.
    ///
    /// Each sample is two signed bytes `[I, Q]`. PocketSDR reads them as
    /// `I - jQ`, so `Q` carries the negated imaginary part. An internal
    /// component of `1.0` is full scale and maps to `127`.
    PocketSdrInt8x2,
}

const INT8_FULL_SCALE: f64 = i8::MAX as f64;

impl OutputCodecSpec {
    /// Largest encoded size of one sample among the codecs.
    pub(crate) const BYTES_PER_SAMPLE: usize = 2;

    /// Appends encoded `samples` to `out` and returns how many I/Q components
    /// exceeded full scale. On error, `out` may hold part of `samples`.
    pub(crate) fn encode(
        self,
        samples: &[Complex32],
        out: &mut Vec<u8>,
    ) -> Result<u64, EngineError> {
        match self {
            Self::PocketSdrInt8x2 => encode_pocketsdr_int8x2(samples, out),
        }
    }
}

fn encode_pocketsdr_int8x2(samples: &[Complex32], out: &mut Vec<u8>) -> Result<u64, EngineError> {
    let mut saturated_component_count = 0;

    for sample in samples {
        if !sample.is_finite() {
            return Err(EngineError::NonFiniteOutputSample {
                re: sample.re,
                im: sample.im,
            });
        }
        for component in [sample.re, -sample.im] {
            if component.abs() > 1.0 {
                saturated_component_count += 1;
            }
            let quantized = (f64::from(component.clamp(-1.0, 1.0)) * INT8_FULL_SCALE).round() as i8;
            out.push(quantized.cast_unsigned());
        }
    }

    Ok(saturated_component_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(samples: &[Complex32]) -> (Vec<i8>, u64) {
        let mut out = Vec::new();
        let saturated = OutputCodecSpec::PocketSdrInt8x2
            .encode(samples, &mut out)
            .unwrap();
        (out.into_iter().map(u8::cast_signed).collect(), saturated)
    }

    #[test]
    fn int8x2_interleaves_i_and_negated_q() {
        let (bytes, saturated) = encode(&[Complex32::new(1.0, 0.5), Complex32::new(-0.25, -1.0)]);

        // 0.5 * 127 = 63.5 rounds away from zero.
        assert_eq!(bytes, [127, -64, -32, 127]);
        assert_eq!(saturated, 0);
    }

    #[test]
    fn int8x2_saturates_symmetrically_and_counts_components() {
        let (bytes, saturated) = encode(&[
            Complex32::new(1.5, 1.5),
            Complex32::new(-f32::MAX, 0.0),
            Complex32::new(1.0, -1.0),
            Complex32::new(1.0_f32.next_up(), 1.0_f32.next_up()),
        ]);

        assert_eq!(bytes, [127, -127, -127, 0, 127, 127, 127, -127]);
        assert_eq!(saturated, 5);
    }

    #[test]
    fn int8x2_avoids_f32_double_rounding_at_halfway_thresholds() {
        // `0.5_f32 / 127.0` rounds slightly below the exact 0.5 / 127 threshold,
        // so multiplying back in `f32` double-rounds onto 0.5 (-> 1).
        let below_half = 0.5_f32 / 127.0;
        let above_half = below_half.next_up();
        assert!(f64::from(below_half) * INT8_FULL_SCALE < 0.5);
        assert_eq!(below_half * 127.0_f32, 0.5_f32);
        assert!(f64::from(above_half) * INT8_FULL_SCALE > 0.5);

        let (bytes, saturated) = encode(&[
            Complex32::new(below_half, below_half),
            Complex32::new(-below_half, -below_half),
            Complex32::new(above_half, above_half),
            Complex32::new(-above_half, -above_half),
        ]);

        assert_eq!(bytes, [0, 0, 0, 0, 1, -1, -1, 1]);
        assert_eq!(saturated, 0);
    }

    #[test]
    fn int8x2_rejects_non_finite_samples() {
        for sample in [
            Complex32::new(f32::NAN, 0.0),
            Complex32::new(0.0, f32::INFINITY),
        ] {
            assert!(matches!(
                OutputCodecSpec::PocketSdrInt8x2.encode(&[sample], &mut Vec::new()),
                Err(EngineError::NonFiniteOutputSample { .. })
            ));
        }
    }
}
