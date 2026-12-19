//! Infrastructure implementations - Concrete adapters for ports

use crate::domain::{FileInfo, ScanConfig, ScanError, ScanResult, DuplicateGroup, Hasher, HashError, Reporter, ReportError, Cleaner, CleanupError};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use sha2::{Digest, Sha256};

/// File system scanner implementation
pub struct FsScanner;

impl FsScanner {
    pub fn new() -> Self {
        Self
    }
}

impl crate::domain::Scanner for FsScanner {
    fn scan(&self, config: &ScanConfig) -> Result<Vec<FileInfo>, ScanError> {
        let mut files = Vec::new();
        walk_dir(&config.root_dir, &mut files, config)?;

        // Filter by min size
        if config.min_size_bytes > 0 {
            files.retain(|f| f.size >= config.min_size_bytes);
        }

        Ok(files)
    }
}

fn walk_dir(dir: &Path, files: &mut Vec<FileInfo>, config: &ScanConfig) -> Result<(), ScanError> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Sin acceso a {}: {}", dir.display(), e);
            return Ok(()); // Skip directory but don't fail
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                eprintln!("Error al leer entrada: {}", e);
                continue;
            }
        };
        let path = entry.path();

        // Skip symlinks unless configured to follow
        if path.is_symlink() && !config.follow_symlinks {
            continue;
        }

        // Skip hidden files unless configured
        if !config.include_hidden {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with('.') {
                    continue;
                }
            }
        }

        if path.is_dir() {
            walk_dir(&path, files, config)?;
        } else if path.is_file() {
            if let Ok(metadata) = fs::metadata(&path) {
                files.push(FileInfo::new(path, metadata.len()));
            }
        }
    }

    Ok(())
}

impl Default for FsScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// SHA256 hasher implementation
pub struct Sha256Hasher {
    buffer_size: usize,
}

impl Sha256Hasher {
    pub fn new() -> Self {
        Self { buffer_size: 65536 }
    }

    pub fn with_buffer_size(buffer_size: usize) -> Self {
        Self { buffer_size }
    }
}

impl Hasher for Sha256Hasher {
    fn hash_file(&self, path: &Path) -> Result<String, HashError> {
        let file = File::open(path).map_err(|e| HashError::Io { path: path.to_path_buf(), source: e })?;
        let mut reader = BufReader::with_capacity(self.buffer_size, file);
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; self.buffer_size];

        loop {
            let n = reader.read(&mut buffer).map_err(|e| HashError::Io { path: path.to_path_buf(), source: e })?;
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

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self::new()
    }
}

/// Parallel hasher decorator - wraps any hasher and runs in parallel
pub struct ParallelHasher<H: Hasher> {
    inner: H,
    _threads: usize,
}

impl<H: Hasher> ParallelHasher<H> {
    pub fn new(inner: H, threads: usize) -> Self {
        Self { inner, _threads: threads.max(1) }
    }
}

impl<H: Hasher + Sync> Hasher for ParallelHasher<H> {
    fn hash_file(&self, path: &Path) -> Result<String, HashError> {
        // For simplicity, delegate to inner - in real impl would use rayon
        self.inner.hash_file(path)
    }

    fn algorithm(&self) -> &'static str {
        self.inner.algorithm()
    }
}

/// Text reporter implementation
pub struct TextReporter {
    output_path: Option<PathBuf>,
}

impl TextReporter {
    pub fn new() -> Self {
        Self { output_path: None }
    }

    pub fn with_output_path(mut self, path: PathBuf) -> Self {
        self.output_path = Some(path);
        self
    }

    pub fn save(&self, content: &str, path: &Path) -> Result<(), ReportError> {
        fs::write(path, content).map_err(ReportError::Io)
    }
}

impl Reporter for TextReporter {
    fn report(&self, result: &ScanResult) -> Result<String, ReportError> {
        let mut output = String::new();

        if result.duplicate_groups.is_empty() {
            output.push_str("No se encontraron archivos duplicados.\n");
        } else {
            output.push_str(&format!("=== DUPLICADOS ({} grupos) ===\n\n", result.duplicate_groups.len()));

            let mut total_wasted = 0;

            for group in &result.duplicate_groups {
                let size = format_size(group.size);
                let wasted = format_size(group.wasted_space);
                total_wasted += group.wasted_space;

                output.push_str(&format!(
                    "[{}] tamano: {} | {} copias | desperdicio: {}\n",
                    &group.hash[..12.min(group.hash.len())],
                    size,
                    group.count,
                    wasted
                ));

                for file in &group.files {
                    output.push_str(&format!("    {}\n", file.path.display()));
                }
                output.push('\n');
            }

            output.push_str(&format!("Espacio desperdiciado total: {}\n", format_size(total_wasted)));
        }

        output.push_str(&format!("Tiempo: {:.2?}\n", result.scan_duration));

        // Save to file if output path configured
        if let Some(path) = &self.output_path {
            self.save(&output, path)?;
        }

        Ok(output)
    }

    fn format_name(&self) -> &'static str {
        "text"
    }
}

impl Default for TextReporter {
    fn default() -> Self {
        Self::new()
    }
}

/// JSON reporter implementation
pub struct JsonReporter {
    output_path: Option<PathBuf>,
}

impl JsonReporter {
    pub fn new() -> Self {
        Self { output_path: None }
    }

    pub fn with_output_path(mut self, path: PathBuf) -> Self {
        self.output_path = Some(path);
        self
    }
}

impl Reporter for JsonReporter {
    fn report(&self, result: &ScanResult) -> Result<String, ReportError> {
        #[derive(serde::Serialize)]
        struct JsonResult {
            total_files_scanned: usize,
            candidates_by_size: usize,
            duplicate_groups: Vec<JsonGroup>,
            total_wasted_space: u64,
            scan_duration_ms: u64,
            hash_errors: usize,
        }

        #[derive(serde::Serialize)]
        struct JsonGroup {
            hash: String,
            size: u64,
            count: usize,
            wasted_space: u64,
            files: Vec<String>,
        }

        let json_result = JsonResult {
            total_files_scanned: result.total_files_scanned,
            candidates_by_size: result.candidates_by_size,
            duplicate_groups: result.duplicate_groups.iter().map(|g| JsonGroup {
                hash: g.hash.clone(),
                size: g.size,
                count: g.count,
                wasted_space: g.wasted_space,
                files: g.files.iter().map(|f| f.path.display().to_string()).collect(),
            }).collect(),
            total_wasted_space: result.total_wasted_space,
            scan_duration_ms: result.scan_duration.as_millis() as u64,
            hash_errors: result.hash_errors,
        };

        serde_json::to_string_pretty(&json_result).map_err(ReportError::Serde)
    }

    fn format_name(&self) -> &'static str {
        "json"
    }
}

impl Default for JsonReporter {
    fn default() -> Self {
        Self::new()
    }
}

/// Interactive cleaner implementation
pub struct InteractiveCleaner;

impl InteractiveCleaner {
    pub fn new() -> Self {
        Self
    }
}

impl Cleaner for InteractiveCleaner {
    fn interactive_cleanup(&self, groups: &[DuplicateGroup]) -> Result<usize, CleanupError> {
        use std::io::{self, Write};

        if groups.is_empty() {
            println!("No hay grupos de duplicados para limpiar.");
            return Ok(0);
        }

        let mut total_deleted = 0;
        let stdin = io::stdin();
        let mut stdout = io::stdout();

        for group in groups {
            loop {
                println!("\n{}", group.format_text());
                println!("  [0] No hacer nada con este grupo");
                print!("Conservar cual? (0-{}): ", group.count);
                stdout.flush().unwrap();

                let mut input = String::new();
                stdin.lock().read_line(&mut input).unwrap();
                let input = input.trim();

                match input.parse::<usize>() {
                    Ok(0) => {
                        println!("Grupo omitido.");
                        break;
                    }
                    Ok(n) if n <= group.count => {
                        let to_keep = &group.files[n - 1];
                        let to_delete: Vec<_> = group.files.iter()
                            .enumerate()
                            .filter(|(i, _)| *i != n - 1)
                            .map(|(_, f)| f)
                            .collect();

                        println!("Conservando: {}", to_keep.path.display());
                        for file in &to_delete {
                            match fs::remove_file(&file.path) {
                                Ok(_) => {
                                    println!("Eliminado: {}", file.path.display());
                                    total_deleted += 1;
                                }
                                Err(e) => {
                                    eprintln!("Error al eliminar {}: {}", file.path.display(), e);
                                }
                            }
                        }
                        break;
                    }
                    _ => {
                        println!("Opcion invalida, ingresa un numero entre 0 y {}.", group.count);
                    }
                }
            }
        }

        println!("\nListo. Archivos eliminados: {}", total_deleted);
        Ok(total_deleted)
    }

    fn dry_run<'a>(&self, groups: &'a [DuplicateGroup]) -> Vec<&'a FileInfo> {
        groups.iter()
            .flat_map(|g| g.to_delete())
            .collect()
    }
}

impl Default for InteractiveCleaner {
    fn default() -> Self {
        Self::new()
    }
}

/// Dry-run cleaner - just shows what would be deleted
pub struct DryRunCleaner;

impl DryRunCleaner {
    pub fn new() -> Self {
        Self
    }
}

impl Cleaner for DryRunCleaner {
    fn interactive_cleanup(&self, _groups: &[DuplicateGroup]) -> Result<usize, CleanupError> {
        Err(CleanupError::InvalidSelection)
    }

    fn dry_run<'a>(&self, groups: &'a [DuplicateGroup]) -> Vec<&'a FileInfo> {
        groups.iter()
            .flat_map(|g| g.to_delete())
            .collect()
    }
}

impl Default for DryRunCleaner {
    fn default() -> Self {
        Self::new()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::Scanner;
    use crate::domain::{FileInfo, ScanConfig, ScanResult, DuplicateGroup};
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[test]
    fn test_fs_scanner_basic() {
        let temp_dir = TempDir::new().unwrap();
        fs::write(temp_dir.path().join("a.txt"), b"hello").unwrap();
        fs::write(temp_dir.path().join("b.txt"), b"world").unwrap();

        let scanner = FsScanner::new();
        let config = ScanConfig::new(temp_dir.path().to_path_buf());
        let files = scanner.scan(&config).unwrap();

        assert_eq!(files.len(), 2);
    }

    #[test]
    fn test_sha256_hasher() {
        let temp_dir = TempDir::new().unwrap();
        let file = temp_dir.path().join("test.txt");
        fs::write(&file, b"contenido de prueba").unwrap();

        let hasher = Sha256Hasher::new();
        let hash = hasher.hash_file(&file).unwrap();

        assert_eq!(hash.len(), 64); // SHA256 = 64 hex chars
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_sha256_hasher_same_content_same_hash() {
        let temp_dir = TempDir::new().unwrap();
        let file1 = temp_dir.path().join("a.txt");
        let file2 = temp_dir.path().join("b.txt");
        fs::write(&file1, b"same content").unwrap();
        fs::write(&file2, b"same content").unwrap();

        let hasher = Sha256Hasher::new();
        let hash1 = hasher.hash_file(&file1).unwrap();
        let hash2 = hasher.hash_file(&file2).unwrap();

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
        let hash1 = hasher.hash_file(&file1).unwrap();
        let hash2 = hasher.hash_file(&file2).unwrap();

        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_sha256_hasher_large_file() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("large.bin");
        let content = vec![0x42u8; 10 * 1024 * 1024]; // 10 MB
        fs::write(&file_path, &content).unwrap();

        let hasher = Sha256Hasher::new();
        let hash = hasher.hash_file(&file_path).unwrap();

        assert_eq!(hash.len(), 64); // 32 bytes = 64 hex chars
    }

    #[test]
    fn test_sha256_hasher_nonexistent_file() {
        let hasher = Sha256Hasher::new();
        let result = hasher.hash_file(Path::new("/nonexistent/file.txt"));

        assert!(result.is_err());
        match result.unwrap_err() {
            HashError::Io { .. } => {}
            _ => panic!("Expected Io error"),
        }
    }

    #[test]
    fn test_text_reporter_empty() {
        let reporter = TextReporter::new();
        let result = ScanResult::new();
        let output = reporter.report(&result).unwrap();

        assert!(output.contains("No se encontraron archivos duplicados"));
    }

    #[test]
    fn test_text_reporter_with_duplicates() {
        let reporter = TextReporter::new();
        let mut result = ScanResult::new();

        let group = DuplicateGroup::new(
            "abcdef1234567890".to_string(),
            vec![
                FileInfo::new(PathBuf::from("/a.txt"), 1024),
                FileInfo::new(PathBuf::from("/b.txt"), 1024),
            ],
        );
        result.add_group(group);

        let output = reporter.report(&result).unwrap();

        assert!(output.contains("DUPLICADOS"));
        assert!(output.contains("1.00 KB"));
        assert!(output.contains("2 copias"));
        assert!(output.contains("/a.txt"));
    }

    #[test]
    fn test_json_reporter() {
        let reporter = JsonReporter::new();
        let mut result = ScanResult::new();

        let group = DuplicateGroup::new(
            "abcdef1234567890".to_string(),
            vec![
                FileInfo::new(PathBuf::from("/a.txt"), 1024),
                FileInfo::new(PathBuf::from("/b.txt"), 1024),
            ],
        );
        result.add_group(group);

        let output = reporter.report(&result).unwrap();
        assert!(output.contains("total_files_scanned"));
        assert!(output.contains("duplicate_groups"));
        assert!(output.contains("abcdef1234567890"));
    }

    #[test]
    fn test_dry_run_cleaner() {
        let cleaner = DryRunCleaner::new();
        let groups = vec![
            DuplicateGroup::new(
                "hash1".to_string(),
                vec![
                    FileInfo::new(PathBuf::from("/a.txt"), 100),
                    FileInfo::new(PathBuf::from("/b.txt"), 100),
                ],
            ),
        ];

        let to_delete = cleaner.dry_run(&groups);
        assert_eq!(to_delete.len(), 1);
        assert_eq!(to_delete[0].path, PathBuf::from("/b.txt"));
    }

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(500), "500 bytes");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(format_size(1536), "1.50 KB");
        assert_eq!(format_size(1024 * 1024), "1.00 MB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.00 GB");
    }

    #[test]
    fn test_duplicate_group_format_text() {
        let group = DuplicateGroup::new(
            "abc123def456".to_string(),
            vec![
                FileInfo::new(PathBuf::from("/path/a.txt"), 1024),
                FileInfo::new(PathBuf::from("/path/b.txt"), 1024),
            ],
        );

        let formatted = group.format_text();
        assert!(formatted.contains("[abc123def456]"));
        assert!(formatted.contains("1.00 KB"));
        assert!(formatted.contains("2 copias"));
        assert!(formatted.contains("/path/a.txt"));
    }
}

/// Mock implementations for testing
#[cfg(test)]
pub mod mocks {
    use crate::domain::{Scanner, Hasher, Reporter, ScanConfig, ScanResult, ScanError, HashError, ReportError, FileInfo};
    use std::collections::HashMap;

    /// Mock scanner for testing
    pub struct MockScanner {
        files: Vec<FileInfo>,
    }

    impl MockScanner {
        pub fn new(files: Vec<FileInfo>) -> Self {
            Self { files }
        }
    }

    impl Scanner for MockScanner {
        fn scan(&self, _config: &ScanConfig) -> Result<Vec<FileInfo>, ScanError> {
            Ok(self.files.clone())
        }
    }

    /// Mock hasher for testing
    pub struct MockHasher {
        hashes: HashMap<String, String>,
    }

    impl MockHasher {
        pub fn new(hashes: Vec<(String, String)>) -> Self {
            let map = hashes.into_iter().collect();
            Self { hashes: map }
        }
    }

    impl Hasher for MockHasher {
        fn hash_file(&self, path: &std::path::Path) -> Result<String, HashError> {
            let key = path.display().to_string();
            self.hashes.get(&key)
                .cloned()
                .ok_or(HashError::Io { path: path.to_path_buf(), source: std::io::Error::new(std::io::ErrorKind::NotFound, "Not found") })
        }

        fn algorithm(&self) -> &'static str {
            "MOCK"
        }
    }

    /// Mock reporter for testing
    pub struct MockReporter;

    impl MockReporter {
        pub fn new() -> Self {
            Self
        }
    }

    impl Reporter for MockReporter {
        fn report(&self, _result: &ScanResult) -> Result<String, ReportError> {
            Ok("mock report".to_string())
        }

        fn format_name(&self) -> &'static str {
            "mock"
        }
    }
}