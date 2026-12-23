mod codec;
mod packetization;
mod runner;
mod sidecar;
mod transport;

pub use self::codec::OutputCodecSpec;
pub use self::packetization::PacketizationSpec;
pub(crate) use self::runner::OutputRunnerState;
pub use self::sidecar::tag_path;
pub use self::transport::TransportSpec;

/// Declarative output specification.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutputSpec {
    pub codec: OutputCodecSpec,
    pub packetization: PacketizationSpec,
    pub transport: TransportSpec,
}

impl OutputSpec {
    /// Creates an output specification.
    #[must_use]
    pub fn new(
        codec: OutputCodecSpec,
        packetization: PacketizationSpec,
        transport: TransportSpec,
    ) -> Self {
        Self {
            codec,
            packetization,
            transport,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use klingsor_domain::{BlockSpec, SampleRateHz};

    use super::*;

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 1023).unwrap()
    }

    #[test]
    fn output_spec_preserves_codec_packetization_and_transport_values() {
        let codec = OutputCodecSpec::PocketSdrInt8x2;
        let packetization = PacketizationSpec::new(block_spec(), 4092).unwrap();
        let transport = TransportSpec::File {
            path: PathBuf::from("out.iq"),
        };

        let output = OutputSpec::new(codec, packetization, transport.clone());

        assert_eq!(output.codec, codec);
        assert_eq!(output.packetization, packetization);
        assert_eq!(output.transport, transport);
    }

    #[test]
    fn output_model_does_not_require_runtime_signal_identity_provider_topology_or_waveform_synthesis(
    ) {
        let packetization =
            PacketizationSpec::new(block_spec(), block_spec().block_samples()).unwrap();
        let output = OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            packetization,
            TransportSpec::Tcp {
                bind: "127.0.0.1:0".parse().unwrap(),
            },
        );

        assert_eq!(output.packetization.packet_samples(), 1023);
    }
}
