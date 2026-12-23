use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

use klingsor_domain::BlockSpec;
use num_complex::Complex32;

use crate::runtime::{EngineError, RuntimeScenario};

use super::sidecar::{tag_path, tag_text};
use super::{OutputCodecSpec, OutputSpec, TransportSpec};

/// Block and saturation counts produced by the output boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OutputSummary {
    pub(crate) block_count: u64,
    pub(crate) saturated_component_count: u64,
}

/// Live output boundary for post-effects composite IQ blocks.
///
/// Blocks are encoded, gathered into packets, and written to `transport` one
/// packet at a time. After an error the output is incomplete and the runner must
/// be dropped.
#[derive(Debug)]
pub(crate) struct OutputRunnerState<W> {
    block_samples: usize,
    blocks_per_packet: usize,
    codec: OutputCodecSpec,
    transport: W,
    sidecar: Option<(PathBuf, String)>,
    packet: Vec<u8>,
    packet_block_count: usize,
    summary: OutputSummary,
}

impl OutputRunnerState<File> {
    /// Creates the output file of a runtime scenario, replacing any existing
    /// file, and stages the PocketSDR `.tag` sidecar to be written on finish.
    pub(crate) fn open(scenario: &RuntimeScenario) -> Result<Self, EngineError> {
        let output = scenario.output();
        let path = match &output.transport {
            TransportSpec::File { path } => path,
            TransportSpec::Tcp { .. } => return Err(EngineError::TcpOutputNotImplemented),
        };
        let sidecar = tag_text(
            output.codec,
            scenario.start_time(),
            scenario.block_spec(),
            scenario.rf_channel(),
        )?;

        let file = File::create(path).map_err(|source| EngineError::OutputTransportOpen {
            path: path.clone(),
            kind: source.kind(),
        })?;
        let sidecar_path = tag_path(path);
        match std::fs::remove_file(&sidecar_path) {
            Ok(()) => {}
            Err(source) if source.kind() == io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(EngineError::OutputSidecarWrite {
                    path: sidecar_path,
                    kind: source.kind(),
                });
            }
        }

        let mut runner = Self::new(scenario.block_spec(), output, file);
        runner.sidecar = Some((sidecar_path, sidecar));
        Ok(runner)
    }
}

impl<W: Write> OutputRunnerState<W> {
    /// `RuntimeScenario` guarantees that packets hold whole blocks.
    fn new(block_spec: BlockSpec, output: &OutputSpec, transport: W) -> Self {
        let block_samples = block_spec.block_samples();
        Self {
            block_samples,
            blocks_per_packet: output.packetization.packet_samples() / block_samples,
            codec: output.codec,
            transport,
            sidecar: None,
            packet: Vec::new(),
            packet_block_count: 0,
            summary: OutputSummary {
                block_count: 0,
                saturated_component_count: 0,
            },
        }
    }

    /// Encodes one post-effects complex block and writes the packet it completes.
    pub(crate) fn accept_post_effects_block(
        &mut self,
        block: &[Complex32],
    ) -> Result<(), EngineError> {
        let expected = self.block_samples;
        let actual = block.len();
        if actual != expected {
            return Err(EngineError::OutputBlockLengthMismatch { expected, actual });
        }

        self.summary.saturated_component_count += self.codec.encode(block, &mut self.packet)?;
        self.summary.block_count += 1;
        self.packet_block_count += 1;

        if self.packet_block_count == self.blocks_per_packet {
            self.write_packet()?;
        }
        Ok(())
    }

    /// Writes the remaining blocks as a shorter final packet, flushes, and
    /// writes any pending sidecar file.
    pub(crate) fn finish(mut self) -> Result<OutputSummary, EngineError> {
        if self.packet_block_count > 0 {
            self.write_packet()?;
        }
        self.transport.flush().map_err(write_error)?;
        drop(self.transport);
        if let Some((path, text)) = self.sidecar {
            std::fs::write(&path, text).map_err(|source| EngineError::OutputSidecarWrite {
                path,
                kind: source.kind(),
            })?;
        }
        Ok(self.summary)
    }

    fn write_packet(&mut self) -> Result<(), EngineError> {
        self.transport
            .write_all(&self.packet)
            .map_err(write_error)?;
        self.packet.clear();
        self.packet_block_count = 0;
        Ok(())
    }
}

fn write_error(source: std::io::Error) -> EngineError {
    EngineError::OutputTransportWrite {
        kind: source.kind(),
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;

    use klingsor_domain::SampleRateHz;

    use super::*;
    use crate::PacketizationSpec;

    const BLOCK_SAMPLES: usize = 4;

    /// Transport that records each write as one packet.
    #[derive(Default)]
    struct PacketLog(Vec<Vec<u8>>);

    impl Write for &mut PacketLog {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.push(bytes.to_vec());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailingTransport;

    impl Write for FailingTransport {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), BLOCK_SAMPLES).unwrap()
    }

    fn output(packet_blocks: usize) -> OutputSpec {
        OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            PacketizationSpec::new(block_spec(), packet_blocks * BLOCK_SAMPLES).unwrap(),
            TransportSpec::File {
                path: PathBuf::from("no/such/directory/out.bin"),
            },
        )
    }

    fn packets(packet_blocks: usize, block_count: usize) -> Vec<Vec<u8>> {
        let mut log = PacketLog::default();
        let mut runner = OutputRunnerState::new(block_spec(), &output(packet_blocks), &mut log);
        for block_index in 0..block_count {
            let block: Vec<_> = (0..BLOCK_SAMPLES)
                .map(|i| Complex32::new((block_index * BLOCK_SAMPLES + i) as f32 / 127.0, 0.0))
                .collect();
            runner.accept_post_effects_block(&block).unwrap();
        }
        runner.finish().unwrap();
        log.0
    }

    #[test]
    fn packet_lengths_follow_packetization_with_a_shorter_final_packet() {
        let lengths = |packet_blocks, block_count| -> Vec<usize> {
            packets(packet_blocks, block_count)
                .iter()
                .map(Vec::len)
                .collect()
        };

        assert_eq!(lengths(1, 3), [8, 8, 8]);
        assert_eq!(lengths(2, 4), [16, 16]);
        assert_eq!(lengths(2, 5), [16, 16, 8]);
    }

    #[test]
    fn packetization_does_not_change_the_byte_stream() {
        let expected: Vec<u8> = (0..5 * BLOCK_SAMPLES as u8).flat_map(|i| [i, 0]).collect();

        for packet_blocks in 1..=6 {
            assert_eq!(packets(packet_blocks, 5).concat(), expected);
        }
    }

    #[test]
    fn packet_longer_than_the_run_is_written_once() {
        assert_eq!(packets(usize::MAX / BLOCK_SAMPLES, 3).len(), 1);
    }

    #[test]
    fn output_runner_rejects_incorrectly_sized_block() {
        let mut runner = OutputRunnerState::new(block_spec(), &output(1), Vec::new());

        assert_eq!(
            runner.accept_post_effects_block(&[Complex32::new(1.0, -1.0); BLOCK_SAMPLES - 1]),
            Err(EngineError::OutputBlockLengthMismatch {
                expected: BLOCK_SAMPLES,
                actual: BLOCK_SAMPLES - 1,
            })
        );
    }

    #[test]
    fn saturated_components_accumulate_across_blocks() {
        let mut runner = OutputRunnerState::new(block_spec(), &output(1), Vec::new());
        for _ in 0..2 {
            runner
                .accept_post_effects_block(&[Complex32::new(2.0, 0.0); BLOCK_SAMPLES])
                .unwrap();
        }

        assert_eq!(
            runner.finish(),
            Ok(OutputSummary {
                block_count: 2,
                saturated_component_count: 8,
            })
        );
    }

    #[test]
    fn transport_write_failure_is_reported() {
        let mut runner = OutputRunnerState::new(block_spec(), &output(1), FailingTransport);

        assert_eq!(
            runner.accept_post_effects_block(&[Complex32::new(0.0, 0.0); BLOCK_SAMPLES]),
            Err(EngineError::OutputTransportWrite {
                kind: io::ErrorKind::StorageFull,
            })
        );
    }
}
