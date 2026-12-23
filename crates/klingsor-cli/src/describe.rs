//! Text listing of a normalized scenario.

use core::fmt::Write;

use klingsor_engine::{
    NavigationMessageSpec, OutputCodecSpec, RuntimeScenario, SignalBlockStateProviderSpec,
    TransportSpec,
};
use klingsor_nav::EarthOrientationSpec;

use crate::normalize::intermediate_frequency_hz;
use crate::time::{format_duration, format_start_time};

pub(crate) fn describe(scenario: &RuntimeScenario) -> String {
    let mut text = String::new();
    write_description(&mut text, scenario).expect("writing to a String cannot fail");
    text
}

fn write_description(text: &mut String, scenario: &RuntimeScenario) -> core::fmt::Result {
    let block_spec = scenario.block_spec();
    let start_time =
        format_start_time(scenario.start_time()).expect("a parsed start time has a calendar form");

    writeln!(text, "start_time: {start_time}")?;
    writeln!(text, "duration: {}", format_duration(scenario.duration()))?;
    writeln!(
        text,
        "sample_rate_hz: {}",
        block_spec.sample_rate_hz().get()
    )?;
    writeln!(text, "block_samples: {}", block_spec.block_samples())?;
    writeln!(text, "block_count: {}", scenario.run_block_count())?;
    writeln!(
        text,
        "lo_frequency_hz: {}",
        scenario.rf_channel().lo_frequency_hz()
    )?;
    match scenario.earth_orientation() {
        EarthOrientationSpec::RotationOnly => writeln!(text, "earth_orientation: rotation_only")?,
    }

    writeln!(text, "signals:")?;
    for signal in scenario.signals() {
        let satellite = signal.spec.satellite;
        let if_hz = intermediate_frequency_hz(&signal.spec, scenario.rf_channel())
            .expect("a validated signal has a nominal frequency");
        writeln!(
            text,
            "  id={} {:?} PRN {} {:?} if_hz={if_hz}",
            signal.id.get(),
            satellite.constellation,
            satellite.number,
            signal.spec.code,
        )?;
    }

    match scenario.state_provider() {
        SignalBlockStateProviderSpec::Explicit(explicit) => {
            writeln!(text, "state_provider: explicit")?;
            for entry in &explicit.states {
                let state = entry.initial_block_state;
                writeln!(
                    text,
                    "  id={} doppler_hz={} code_phase_chips={} carrier_phase_cycles={} amplitude={}",
                    entry.id.get(),
                    state.doppler_hz,
                    state.code_phase_chips,
                    state.carrier_phase_cycles,
                    state.amplitude,
                )?;
            }
        }
        SignalBlockStateProviderSpec::BroadcastEphemeris(broadcast) => {
            let receiver = broadcast.receiver;
            writeln!(text, "state_provider: broadcast_ephemeris")?;
            writeln!(
                text,
                "  receiver_ecef_m: [{}, {}, {}]",
                receiver.ecef_x_m(),
                receiver.ecef_y_m(),
                receiver.ecef_z_m()
            )?;
        }
    }
    match scenario.navigation_message() {
        NavigationMessageSpec::None => writeln!(text, "navigation_message: none")?,
        NavigationMessageSpec::Broadcast(data) => writeln!(
            text,
            "navigation_message: broadcast lnav_records={}",
            data.lnav_ephemerides().len()
        )?,
    }

    let output = scenario.output();
    match output.codec {
        OutputCodecSpec::PocketSdrInt8x2 => writeln!(text, "output_codec: pocketsdr_int8x2")?,
    }
    writeln!(
        text,
        "packet_samples: {}",
        output.packetization.packet_samples()
    )?;
    match &output.transport {
        TransportSpec::File { path } => writeln!(text, "transport: file {}", path.display()),
        TransportSpec::Tcp { bind } => writeln!(text, "transport: tcp {bind}"),
    }
}
