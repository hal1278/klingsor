mod assignment;
mod code;
mod synth;

pub(crate) use synth::synthesize_block;

#[cfg(test)]
mod tests {
    use super::assignment::L1CaAssignment;
    use super::code::generate_l1ca_code;

    #[test]
    fn l1ca_code_generation_is_deterministic() {
        let assignment = L1CaAssignment::for_gps_satellite_number(1).unwrap();

        let first = generate_l1ca_code(assignment);
        let second = generate_l1ca_code(assignment);

        assert_eq!(first, second);
    }
}
