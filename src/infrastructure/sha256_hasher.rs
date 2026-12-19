//! SHA256 hasher implementation

use crate::domain::{FileInfo, HashError, Hasher};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

pub struct Sha256Hasher {
    buffer_size: usize,
}

impl Sha256Hasher {
    pub fn new() -> Self {
        Self {
            buffer_size: 65536, // 64KB buffer
        }
    }

    pub fn with_buffer_size(buffer_size: usize) -> Self {
        Self { buffer_size }
    }
}

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher for Sha256Hasher {
    fn hash_file(&self, file: &FileInfo) -> Result<String, HashError> {
        let path = &file.path;
        let file = File::open(path).map_err(|e| HashError::Io(e))?;
        let mut reader = BufReader::with_capacity(self.buffer_size, file);
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; self.buffer_size];

        loop {
            let n = reader.read(&mut buffer).map_err(|e| HashError::Io(e))?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
        }

        Ok(format!("{:x}", hasher.finalize()))
    }

    fn algorithm(&self) -> &'static str {
        "SHA256"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::FileInfo;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_sha256_hasher_basic() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        fs::write(&file_path, b"hello world").unwrap();

        let file_info = FileInfo::new(file_path, 11);
        let hasher = Sha256Hasher::new();
        let hash = hasher.hash_file(&file_info).unwrap();

        // SHA256 of "hello world"
        assert_eq!(hash, "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9");
    }

    #[test]
    fn test_sha256_hasher_same_content_same_hash() {
        let temp_dir = TempDir::new().unwrap();
        let file1 = temp_dir.path().join("a.txt");
        let file2 = temp_dir.path().join("b.txt");
        fs::write(&file1, b"same content").unwrap();
        fs::write(&file2, b"same content").unwrap();

        let hasher = Sha256Hasher::new();
        let hash1 = hasher.hash_file(&FileInfo::new(file1, 12)).unwrap();
        let hash2 = hasher.hash_file(&FileInfo::new(file2, 12)).unwrap();

        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_sha256_hasher_different_content_different_hash() {
        let temp_dir = TempDir::new().unwrap();
        let file1 = temp_dir.path().join("a.txt");
        let file2 = temp_dir.path().join("b.txt");
        fs::write(&file1, b"content a").unwrap();
        fs::write(&file2, b"content b").unwrap();

        let hasher = Sha256Hasher::new();
        let hash1 = hasher.hash_file(&FileInfo::new(file1, 9)).unwrap();
        let hash2 = hasher.hash_file(&FileInfo::new(file2, 9)).unwrap();

        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_sha256_hasher_large_file() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("large.bin");
        let content = vec![0x42u8; 10 * 1024 * 1024]; // 10 MB
        fs::write(&file_path, &content).unwrap();

        let hasher = Sha256Hasher::new();
        let hash = hasher.hash_file(&FileInfo::new(file_path, content.len() as u64)).unwrap();

        assert_eq!(hash.len(), 64); // 32 bytes = 64 hex chars
    }

    #[test]
    fn test_sha256_hasher_nonexistent_file() {
        let hasher = Sha256Hasher::new();
        let file_info = FileInfo::new(std::path::PathBuf::from("/nonexistent/file.txt"), 100);
        let result = hasher.hash_file(&file_info);

        assert!(result.is_err());
        match result.unwrap_err() {
            HashError::Io(_) => {}
            _ => panic!("Expected Io error"),
        }
    }
}