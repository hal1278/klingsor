/// Declarative model for converting between `Ecef` and `Inertial`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EarthOrientationSpec {
    /// Earth rotation angle only, with `Inertial` aligned to `Ecef` at the
    /// scenario start time.
    ///
    /// The resulting `Inertial` is an ECEF-aligned quasi-inertial frame, not
    /// GCRS. Inertial-native inputs are not accepted with this model.
    RotationOnly,
}
