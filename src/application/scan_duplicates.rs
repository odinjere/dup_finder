//! Application layer - Scan Use Case
//! Orchestrates the duplicate scanning workflow

use crate::domain::{DuplicateGroup, FileInfo, Hasher, Reporter, ScanConfig, ScanResult, ScanError, ReportError, Scanner};
use std::collections::HashMap;
use std::time::Instant;

/// Use case for scanning duplicate files
pub struct ScanDuplicatesUseCase<S, H, R>
where
    S: Scanner,
    H: Hasher,
    R: Reporter,
{
    scanner: S,
    hasher: H,
    reporter: R,
}

impl<S, H, R> ScanDuplicatesUseCase<S, H, R>
where
    S: Scanner,
    H: Hasher,
    R: Reporter,
{
    pub fn new(scanner: S, hasher: H, reporter: R) -> Self {
        Self { scanner, hasher, reporter }
    }

    /// Execute the full duplicate scan workflow
    pub fn execute(&self, config: &ScanConfig) -> Result<ScanResult, ScanError> {
        let start = Instant::now();

        // Step 1: Scan all files
        let files = self.scanner.scan(config)?;
        let total_files = files.len();

        // Step 2: Group by size (candidates for hashing)
        let by_size = self.scanner.group_by_size(files);
        let candidates: usize = by_size.values().filter(|v| v.len() > 1).map(|v| v.len()).sum();

        // Step 3: Hash candidates and group by hash
        let mut by_hash: HashMap<String, Vec<FileInfo>> = HashMap::new();
        let mut hash_errors = 0;

        for (_size, group) in by_size {
            if group.len() < 2 {
                continue; // Single file can't be duplicate
            }

            for file in group {
                match self.hasher.hash_file(&file.path) {
                    Ok(hash) => {
                        by_hash.entry(hash).or_default().push(file);
                    }
                    Err(e) => {
                        eprintln!("Error hashing {}: {}", file.path.display(), e);
                        hash_errors += 1;
                    }
                }
            }
        }

        // Step 4: Build duplicate groups
        let mut result = ScanResult::new();
        result.total_files_scanned = total_files;
        result.candidates_by_size = candidates;
        result.hash_errors = hash_errors;

        for (hash, files) in by_hash {
            if files.len() > 1 {
                let group = DuplicateGroup::new(hash, files);
                result.add_group(group);
            }
        }

        // Step 5: Sort by size descending (largest waste first)
        result.sort_by_size_desc();
        result.scan_duration = start.elapsed();

        Ok(result)
    }

    /// Generate report using configured reporter
    pub fn generate_report(&self, result: &ScanResult) -> Result<String, ReportError> {
        self.reporter.report(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{FileInfo, ScanConfig};
    use crate::infrastructure::mocks::{MockScanner, MockHasher, MockReporter};
    use std::path::PathBuf;

    #[test]
    fn test_scan_use_case_execution() {
        let scanner = MockScanner::new(vec![
            FileInfo::new(PathBuf::from("/a.txt"), 100),
            FileInfo::new(PathBuf::from("/b.txt"), 100),
            FileInfo::new(PathBuf::from("/c.txt"), 200),
        ]);
        let hasher = MockHasher::new(vec![
            ("/a.txt".to_string(), "hash1".to_string()),
            ("/b.txt".to_string(), "hash1".to_string()),
            ("/c.txt".to_string(), "hash2".to_string()),
        ]);
        let reporter = MockReporter::new();

        let use_case = ScanDuplicatesUseCase::new(scanner, hasher, reporter);
        let config = ScanConfig::new(PathBuf::from("/test"));

        let result = use_case.execute(&config).unwrap();

        assert_eq!(result.total_files_scanned, 3);
        assert_eq!(result.candidates_by_size, 2); // a.txt and b.txt have same size
        assert_eq!(result.duplicate_groups.len(), 1);
        assert_eq!(result.duplicate_groups[0].count, 2);
    }

    #[test]
    fn test_scan_no_duplicates() {
        let scanner = MockScanner::new(vec![
            FileInfo::new(PathBuf::from("/a.txt"), 100),
            FileInfo::new(PathBuf::from("/b.txt"), 200),
        ]);
        let hasher = MockHasher::new(vec![]);
        let reporter = MockReporter::new();

        let use_case = ScanDuplicatesUseCase::new(scanner, hasher, reporter);
        let config = ScanConfig::new(PathBuf::from("/test"));

        let result = use_case.execute(&config).unwrap();

        assert_eq!(result.duplicate_groups.len(), 0);
    }

    #[test]
    fn test_scan_with_min_size_filter() {
        let scanner = MockScanner::new(vec![
            FileInfo::new(PathBuf::from("/small.txt"), 100),      // < 1MB
            FileInfo::new(PathBuf::from("/large1.txt"), 2_000_000), // > 1MB
            FileInfo::new(PathBuf::from("/large2.txt"), 2_000_000), // > 1MB
        ]);
        let hasher = MockHasher::new(vec![
            ("/large1.txt".to_string(), "hash1".to_string()),
            ("/large2.txt".to_string(), "hash1".to_string()),
        ]);
        let reporter = MockReporter::new();

        let use_case = ScanDuplicatesUseCase::new(scanner, hasher, reporter);
        let config = ScanConfig::new(PathBuf::from("/test")).with_min_size(1);

        let result = use_case.execute(&config).unwrap();

        // Only large files should be candidates (min 1MB)
        assert_eq!(result.candidates_by_size, 2);
        assert_eq!(result.duplicate_groups.len(), 1);
    }
}