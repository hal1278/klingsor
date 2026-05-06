use std::net::SocketAddr;
use std::path::PathBuf;

/// Declarative output transport specification.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TransportSpec {
    /// File output destination.
    File { path: PathBuf },
    /// TCP output bind address.
    Tcp { bind: SocketAddr },
}
