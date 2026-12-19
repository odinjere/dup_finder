//! dup_finder - Find and clean duplicate files
//! 
//! Architecture: Clean Architecture / Hexagonal Architecture
//! - domain: Pure business logic (models, ports/traits)
//! - application: Use cases (orchestration)
//! - infrastructure: Adapters (FS, hashing, reporting, cleaning)
//! - cli: Entry point, argument parsing, dependency wiring

pub mod application;
pub mod cli;
pub mod domain;
pub mod infrastructure;

#[cfg(test)]
mod tests {
    use crate::domain::ScanConfig;
    use crate::infrastructure::{FsScanner, Sha256Hasher, TextReporter};
    use crate::application::ScanDuplicatesUseCase;
    use tempfile::TempDir;

    #[test]
    fn test_full_integration_scan() {
        let temp_dir = TempDir::new().unwrap();
        std::fs::write(temp_dir.path().join("a.txt"), b"same content").unwrap();
        std::fs::write(temp_dir.path().join("b.txt"), b"same content").unwrap();
        std::fs::write(temp_dir.path().join("c.txt"), b"different").unwrap();

        let config = ScanConfig::new(temp_dir.path().to_path_buf());
        let scanner = FsScanner::new();
        let hasher = Sha256Hasher::new();
        let reporter = TextReporter::new();

        let use_case = ScanDuplicatesUseCase::new(scanner, hasher, reporter);
        let result = use_case.execute(&config).unwrap();

        assert_eq!(result.total_files_scanned, 3);
        assert_eq!(result.duplicate_groups.len(), 1);
        assert_eq!(result.duplicate_groups[0].count, 2);
    }
}