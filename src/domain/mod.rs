//! Domain layer - Pure business logic, no I/O dependencies

pub mod model;

pub use model::{
    Cleaner, CleanupError, DuplicateGroup, FileInfo, Hasher, HashError, Reporter, ReportError,
    ScanConfig, ScanError, ScanResult, Scanner,
};