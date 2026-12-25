/// IS-GPS-200 / IS-QZSS-PNT value of $\pi$ used for semi-circle angle scaling.
#[allow(clippy::approx_constant)]
pub const GPS_PI: f64 = 3.141_592_653_589_8;

const URA_UPPER_BOUNDS_M: [f64; 15] = [
    2.4, 3.4, 4.85, 6.85, 9.65, 13.65, 24.0, 48.0, 96.0, 192.0, 384.0, 768.0, 1536.0, 3072.0,
    6144.0,
];

// IS-GPS-200 / IS-QZSS-PNT LNAV scale factors (LSB).
pub const LSB_F0: f64 = 1.0 / ((1_u64 << 31) as f64);
pub const LSB_F1: f64 = 1.0 / ((1_u64 << 43) as f64);
pub const LSB_F2: f64 = 1.0 / ((1_u64 << 55) as f64);
pub const LSB_TGD: f64 = 1.0 / ((1_u64 << 31) as f64);
pub const LSB_C_METERS: f64 = 1.0 / ((1_u64 << 5) as f64);
pub const LSB_C_RAD: f64 = 1.0 / ((1_u64 << 29) as f64);
pub const LSB_ECC: f64 = 1.0 / ((1_u64 << 33) as f64);
pub const LSB_SQRT_A: f64 = 1.0 / ((1_u64 << 19) as f64);
pub const LSB_ANGLE: f64 = GPS_PI / ((1_u64 << 31) as f64);
pub const LSB_RATE: f64 = GPS_PI / ((1_u64 << 43) as f64);

/// Maps SV accuracy [m] to the 4-bit IS-GPS-200 URA index (`0..=15`).
///
/// Follows IS-GPS-200 Section 20.3.3.3.1.3 upper bounds (matching MRTKLIB `uraindex`).
/// Returns `None` for negative or non-finite values.
#[must_use]
pub fn ura_index_from_meters(sv_accuracy_m: f64) -> Option<u8> {
    if !sv_accuracy_m.is_finite() || sv_accuracy_m < 0.0 {
        return None;
    }
    for (idx, &upper_bound) in URA_UPPER_BOUNDS_M.iter().enumerate() {
        if sv_accuracy_m <= upper_bound {
            return Some(idx as u8);
        }
    }
    Some(15)
}

/// Rounds `value` to the nearest integer multiple of `lsb`, ties away from zero.
#[must_use]
pub fn quantize(value: f64, lsb: f64) -> f64 {
    (value / lsb).round()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantizedComparison {
    Identical,
    SameBin,
    DifferentBin,
}

#[must_use]
pub fn compare_quantized(a: f64, b: f64, lsb: f64) -> QuantizedComparison {
    if a == b {
        return QuantizedComparison::Identical;
    }
    if !a.is_finite() || !b.is_finite() || !lsb.is_finite() || lsb <= 0.0 {
        return QuantizedComparison::DifferentBin;
    }
    let qa = quantize(a, lsb);
    let qb = quantize(b, lsb);
    if qa.is_finite() && qb.is_finite() && qa == qb {
        QuantizedComparison::SameBin
    } else {
        QuantizedComparison::DifferentBin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ura_index_matches_is_gps_200_upper_bounds() {
        assert_eq!(ura_index_from_meters(0.0), Some(0));
        assert_eq!(ura_index_from_meters(2.0), Some(0));
        assert_eq!(ura_index_from_meters(2.4), Some(0));
        assert_eq!(ura_index_from_meters(2.8), Some(1));
        assert_eq!(ura_index_from_meters(3.4), Some(1));
        assert_eq!(ura_index_from_meters(6144.0), Some(14));
        assert_eq!(ura_index_from_meters(6144.1), Some(15));
        assert_eq!(ura_index_from_meters(8192.0), Some(15));
        assert_eq!(ura_index_from_meters(-0.1), None);
        assert_eq!(ura_index_from_meters(f64::NAN), None);
        assert_eq!(ura_index_from_meters(f64::INFINITY), None);
    }

    #[test]
    fn compare_quantized_distinguishes_exact_same_bin_and_different_bin() {
        assert_eq!(
            compare_quantized(1.0, 1.0, LSB_F0),
            QuantizedComparison::Identical
        );
        let base = 6.236_229_091_883e-5_f64;
        assert_eq!(
            compare_quantized(base, base + 1e-13, LSB_F0),
            QuantizedComparison::SameBin
        );
        assert_eq!(
            compare_quantized(base, base + 1e-9, LSB_F0),
            QuantizedComparison::DifferentBin
        );
        assert_eq!(
            compare_quantized(base, f64::NAN, LSB_F0),
            QuantizedComparison::DifferentBin
        );
    }

    #[test]
    fn compare_quantized_handles_half_lsb_and_bin_boundary() {
        assert_eq!(
            compare_quantized(0.0, 0.49 * LSB_F0, LSB_F0),
            QuantizedComparison::SameBin
        );
        assert_eq!(
            compare_quantized(0.0, 0.5 * LSB_F0, LSB_F0),
            QuantizedComparison::DifferentBin
        );
        assert_eq!(
            compare_quantized(0.0, -0.49 * LSB_F0, LSB_F0),
            QuantizedComparison::SameBin
        );
        assert_eq!(
            compare_quantized(0.0, -0.5 * LSB_F0, LSB_F0),
            QuantizedComparison::DifferentBin
        );
        assert_eq!(
            compare_quantized(0.4 * LSB_F0, 0.6 * LSB_F0, LSB_F0),
            QuantizedComparison::DifferentBin
        );
    }
}
