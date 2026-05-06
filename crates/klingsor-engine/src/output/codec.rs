/// Declarative output codec specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutputCodecSpec {
    /// PocketSDR compatibility profile.
    ///
    /// This variant names the profile only. Byte-level details are unresolved
    /// and no encoder is implemented in this slice.
    PocketSdrIq8,
}
