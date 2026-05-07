/// Declarative output codec specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputCodecSpec {
    /// PocketSDR INT8X2 compatibility profile.
    ///
    /// This variant names the profile only. No byte-level encoder is
    /// implemented in this slice.
    PocketSdrInt8x2,
}
