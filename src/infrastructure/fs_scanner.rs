//! File system scanner implementation

use crate::domain::{FileInfo, ScanConfig, ScanError, Scanner};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub struct FsScanner;

impl FsScanner {
    pub fn new() -> Self {
        Self
    }
}

impl Default for FsScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl Scanner for FsScanner {
    fn scan(&self, config: &ScanConfig) -> Result<Vec<FileInfo>, ScanError> {
        let mut files = Vec::new();

        for entry in WalkDir::new(&config.root_dir)
            .follow_links(false) // Don't follow symlinks
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();

            // Skip if not a file
            if !path.is_file() {
                continue;
            }

            // Skip symlinks
            if path.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
                continue;
            }

            // Get metadata
            let metadata = match fs::metadata(path) {
                Ok(m) => m,
                Err(_) => continue, // Skip unreadable files
            };

            // Skip if smaller than minimum size
            if metadata.len() < config.min_size_bytes {
                continue;
            }

            // Skip empty files (size 0)
            if metadata.len() == 0 {
                continue;
            }

            files.push(FileInfo::new(path.to_path_buf(), metadata.len())
                .with_modified(metadata.modified().ok()));
        }

        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ScanConfig;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_fs_scanner_basic() {
        let temp_dir = TempDir::new().unwrap();
        fs::write(temp_dir.path().join("a.txt"), b"content").unwrap();
        fs::write(temp_dir.path().join("b.txt"), b"content").unwrap();
        fs::write(temp_dir.path().join("c.txt"), b"other").unwrap();

        let config = ScanConfig::new(temp_dir.path().to_path_buf());
        let scanner = FsScanner::new();
        let files = scanner.scan(&config).unwrap();

        assert_eq!(files.len(), 3);
    }

    #[test]
    fn test_fs_scanner_min_size_filter() {
        let temp_dir = TempDir::new().unwrap();
        fs::write(temp_dir.path().join("small.txt"), b"x").unwrap(); // 1 byte
        fs::write(temp_dir.path().join("large.txt"), b"xxxxxxxxxx").unwrap(); // 10 bytes

        let config = ScanConfig::new(temp_dir.path().to_path_buf())
            .with_min_size(1); // 1 MB = 1,048,576 bytes
        let scanner = FsScanner::new();
        let files = scanner.scan(&config).unwrap();

        // Both should be filtered out (smaller than 1MB)
        assert_eq!(files.len(), 0);
    }

    #[test]
    fn test_fs_scanner_skips_symlinks() {
        let temp_dir = TempDir::new().unwrap();
        let target = temp_dir.path().join("target.txt");
        fs::write(&target, b"target").unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&target, temp_dir.path().join("link.txt")).unwrap();
        }

        let config = ScanConfig::new(temp_dir.path().to_path_buf());
        let scanner = FsScanner::new();
        let files = scanner.scan(&config).unwrap();

        // Should only find target.txt, not the symlink
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path.file_name().unwrap(), "target.txt");
    }

    #[test]
    fn test_fs_scanner_recursive() {
        let temp_dir = TempDir::new().unwrap();
        fs::create_dir(temp_dir.path().join("subdir")).unwrap();
        fs::write(temp_dir.path().join("root.txt"), b"root").unwrap();
        fs::write(temp_dir.path().join("subdir").join("nested.txt"), b"nested").unwrap();

        let config = ScanConfig::new(temp_dir.path().to_path_buf());
        let scanner = FsScanner::new();
        let files = scanner.scan(&config).unwrap();

        assert_eq!(files.len(), 2);
    }
}