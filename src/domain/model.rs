//! Domain models and ports (traits) - Pure Rust, no I/O dependencies
//! This is the core domain layer following Clean Architecture

use std::path::PathBuf;
use std::collections::HashMap;

/// Represents a file with its metadata
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileInfo {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
}

impl FileInfo {
    pub fn new(path: PathBuf, size: u64) -> Self {
        Self {
            path,
            size,
            modified: None,
        }
    }

    pub fn with_modified(mut self, modified: std::time::SystemTime) -> Self {
        self.modified = Some(modified);
        self
    }
}

/// A group of duplicate files sharing the same hash
#[derive(Debug, Clone, PartialEq)]
pub struct DuplicateGroup {
    pub hash: String,
    pub files: Vec<FileInfo>,
    pub size: u64,          // Size of each file (all same)
    pub count: usize,       // Number of duplicates
    pub wasted_space: u64,  // size * (count - 1)
}

impl DuplicateGroup {
    pub fn new(hash: String, files: Vec<FileInfo>) -> Self {
        let size = files.first().map(|f| f.size).unwrap_or(0);
        let count = files.len();
        let wasted_space = size * (count.saturating_sub(1) as u64);
        Self {
            hash,
            files,
            size,
            count,
            wasted_space,
        }
    }

    /// Returns the file to keep (first by default, can be overridden by policy)
    pub fn keeper(&self) -> Option<&FileInfo> {
        self.files.first()
    }

    /// Returns files to delete (all except keeper)
    pub fn to_delete(&self) -> Vec<&FileInfo> {
        self.files.iter().skip(1).collect()
    }

    /// Format group as text for CLI output
    pub fn format_text(&self) -> String {
        let size = format_size(self.size);
        let wasted = format_size(self.wasted_space);

        format!(
            "[{}] tamano: {} | {} copias | desperdicio: {}\n{}",
            &self.hash[..12.min(self.hash.len())],
            size,
            self.count,
            wasted,
            self.files
                .iter()
                .map(|f| format!("    {}", f.path.display()))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

/// Helper function to format file sizes
fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} bytes", bytes)
    }
}

/// Configuration for scanning
#[derive(Debug, Clone, Default)]
pub struct ScanConfig {
    pub root_dir: PathBuf,
    pub min_size_bytes: u64,
    pub follow_symlinks: bool,
    pub include_hidden: bool,
}

impl ScanConfig {
    pub fn new(root_dir: PathBuf) -> Self {
        Self {
            root_dir,
            min_size_bytes: 0,
            follow_symlinks: false,
            include_hidden: false,
        }
    }

    pub fn with_min_size(mut self, min_mb: u64) -> Self {
        self.min_size_bytes = min_mb * 1024 * 1024;
        self
    }
}

/// Result of a scan operation
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub total_files_scanned: usize,
    pub candidates_by_size: usize,
    pub duplicate_groups: Vec<DuplicateGroup>,
    pub total_wasted_space: u64,
    pub scan_duration: std::time::Duration,
    pub hash_errors: usize,
    pub permission_errors: usize,
}

impl ScanResult {
    pub fn new() -> Self {
        Self {
            total_files_scanned: 0,
            candidates_by_size: 0,
            duplicate_groups: Vec::new(),
            total_wasted_space: 0,
            scan_duration: std::time::Duration::ZERO,
            hash_errors: 0,
            permission_errors: 0,
        }
    }

    pub fn add_group(&mut self, group: DuplicateGroup) {
        self.total_wasted_space += group.wasted_space;
        self.duplicate_groups.push(group);
    }

    pub fn sort_by_size_desc(&mut self) {
        self.duplicate_groups.sort_by(|a, b| b.size.cmp(&a.size));
    }
}

impl Default for ScanResult {
    fn default() -> Self {
        Self::new()
    }
}

/// Port: File system scanner - abstracts directory traversal
pub trait Scanner: Send + Sync {
    /// Scan directory and return all files (with basic metadata)
    fn scan(&self, config: &ScanConfig) -> Result<Vec<FileInfo>, ScanError>;

    /// Get files grouped by size (for duplicate candidate detection)
    fn group_by_size(&self, files: Vec<FileInfo>) -> HashMap<u64, Vec<FileInfo>> {
        let mut groups: HashMap<u64, Vec<FileInfo>> = HashMap::new();
        for file in files {
            if file.size >= 1 { // Skip empty files
                groups.entry(file.size).or_default().push(file);
            }
        }
        groups
    }
}

impl Scanner for Box<dyn Scanner> {
    fn scan(&self, config: &ScanConfig) -> Result<Vec<FileInfo>, ScanError> {
        (**self).scan(config)
    }
}

/// Port: Content hasher - abstracts hash algorithm
pub trait Hasher: Send + Sync {
    /// Hash a file and return hex string
    fn hash_file(&self, path: &std::path::Path) -> Result<String, HashError>;

    /// Algorithm name for reporting
    fn algorithm(&self) -> &'static str;
}

impl Hasher for Box<dyn Hasher> {
    fn hash_file(&self, path: &std::path::Path) -> Result<String, HashError> {
        (**self).hash_file(path)
    }

    fn algorithm(&self) -> &'static str {
        (**self).algorithm()
    }
}

/// Port: Reporter - abstracts output format
pub trait Reporter: Send + Sync {
    /// Report scan results
    fn report(&self, result: &ScanResult) -> Result<String, ReportError>;

    /// Save report to file (default: write to file)
    fn save(&self, content: &str, path: &std::path::Path) -> Result<(), ReportError> {
        std::fs::write(path, content).map_err(ReportError::Io)
    }

    /// Report format name
    fn format_name(&self) -> &'static str;
}

impl Reporter for Box<dyn Reporter> {
    fn report(&self, result: &ScanResult) -> Result<String, ReportError> {
        (**self).report(result)
    }

    fn save(&self, content: &str, path: &std::path::Path) -> Result<(), ReportError> {
        (**self).save(content, path)
    }

    fn format_name(&self) -> &'static str {
        (**self).format_name()
    }
}

/// Port: Cleaner - abstracts duplicate removal
pub trait Cleaner: Send + Sync {
    /// Interactive cleanup - returns number of files deleted
    fn interactive_cleanup(&self, groups: &[DuplicateGroup]) -> Result<usize, CleanupError>;

    /// Dry-run cleanup - returns what would be deleted
    fn dry_run<'a>(&self, groups: &'a [DuplicateGroup]) -> Vec<&'a FileInfo>;
}

impl Cleaner for Box<dyn Cleaner> {
    fn interactive_cleanup(&self, groups: &[DuplicateGroup]) -> Result<usize, CleanupError> {
        (**self).interactive_cleanup(groups)
    }

    fn dry_run<'a>(&self, groups: &'a [DuplicateGroup]) -> Vec<&'a FileInfo> {
        (**self).dry_run(groups)
    }
}

/// Domain errors
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Permission denied: {path}")]
    PermissionDenied { path: PathBuf },
    #[error("Path not found: {path}")]
    NotFound { path: PathBuf },
    #[error("Not a directory: {path}")]
    NotADirectory { path: PathBuf },
}

#[derive(Debug, thiserror::Error)]
pub enum HashError {
    #[error("I/O error reading {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("Permission denied: {path}")]
    PermissionDenied { path: PathBuf },
}

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum CleanupError {
    #[error("I/O error deleting {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("Permission denied deleting {path}")]
    PermissionDenied { path: PathBuf },
    #[error("User cancelled")]
    Cancelled,
    #[error("Invalid selection")]
    InvalidSelection,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_info_creation() {
        let path = PathBuf::from("/test/file.txt");
        let info = FileInfo::new(path.clone(), 1024);
        assert_eq!(info.path, path);
        assert_eq!(info.size, 1024);
        assert!(info.modified.is_none());
    }

    #[test]
    fn test_duplicate_group_calculations() {
        let files = vec![
            FileInfo::new(PathBuf::from("/a.txt"), 100),
            FileInfo::new(PathBuf::from("/b.txt"), 100),
            FileInfo::new(PathBuf::from("/c.txt"), 100),
        ];
        let group = DuplicateGroup::new("abc123".to_string(), files);
        assert_eq!(group.size, 100);
        assert_eq!(group.count, 3);
        assert_eq!(group.wasted_space, 200); // 100 * (3-1)
        assert_eq!(group.keeper(), Some(&group.files[0]));
        assert_eq!(group.to_delete().len(), 2);
    }

    #[test]
    fn test_scan_config_builder() {
        let config = ScanConfig::new(PathBuf::from("/tmp"))
            .with_min_size(10);
        assert_eq!(config.root_dir, PathBuf::from("/tmp"));
        assert_eq!(config.min_size_bytes, 10 * 1024 * 1024);
    }

    #[test]
    fn test_scan_result_accumulation() {
        let mut result = ScanResult::new();
        let group = DuplicateGroup::new("hash1".to_string(), vec![
            FileInfo::new(PathBuf::from("/a.txt"), 100),
            FileInfo::new(PathBuf::from("/b.txt"), 100),
        ]);
        result.add_group(group);
        assert_eq!(result.total_wasted_space, 100);
        assert_eq!(result.duplicate_groups.len(), 1);
    }
}