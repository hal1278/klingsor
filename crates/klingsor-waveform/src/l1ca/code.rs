use super::assignment::L1CaAssignment;

pub(crate) const L1CA_CODE_CHIPS: usize = 1023;

pub(crate) fn generate_l1ca_code(assignment: L1CaAssignment) -> [f32; L1CA_CODE_CHIPS] {
    let (g1, g2) = generate_lfsr_sequences();
    let mut code = [0.0; L1CA_CODE_CHIPS];

    for chip_index in 0..L1CA_CODE_CHIPS {
        let ca_bit = match assignment {
            L1CaAssignment::GpsG2Taps { tap1, tap2 } => {
                g1[chip_index] ^ g2_tap_output(tap1, tap2, chip_index)
            }
            L1CaAssignment::G2Delay { delay_chips } => {
                let delayed_index = (chip_index + L1CA_CODE_CHIPS
                    - (delay_chips % L1CA_CODE_CHIPS))
                    % L1CA_CODE_CHIPS;
                g1[chip_index] ^ g2[delayed_index]
            }
        };
        code[chip_index] = if ca_bit { -1.0 } else { 1.0 };
    }

    code
}

fn generate_lfsr_sequences() -> ([bool; L1CA_CODE_CHIPS], [bool; L1CA_CODE_CHIPS]) {
    let mut g1_register = [true; 10];
    let mut g2_register = [true; 10];
    let mut g1 = [false; L1CA_CODE_CHIPS];
    let mut g2 = [false; L1CA_CODE_CHIPS];

    for chip_index in 0..L1CA_CODE_CHIPS {
        g1[chip_index] = g1_register[9];
        g2[chip_index] = g2_register[9];

        let g1_feedback = g1_register[2] ^ g1_register[9];
        let g2_feedback = g2_register[1]
            ^ g2_register[2]
            ^ g2_register[5]
            ^ g2_register[7]
            ^ g2_register[8]
            ^ g2_register[9];

        shift(&mut g1_register, g1_feedback);
        shift(&mut g2_register, g2_feedback);
    }

    (g1, g2)
}

fn g2_tap_output(tap1: usize, tap2: usize, chip_index: usize) -> bool {
    let mut register = [true; 10];
    for _ in 0..chip_index {
        let feedback =
            register[1] ^ register[2] ^ register[5] ^ register[7] ^ register[8] ^ register[9];
        shift(&mut register, feedback);
    }

    register[tap1 - 1] ^ register[tap2 - 1]
}

fn shift(register: &mut [bool; 10], feedback: bool) {
    for index in (1..register.len()).rev() {
        register[index] = register[index - 1];
    }
    register[0] = feedback;
}
