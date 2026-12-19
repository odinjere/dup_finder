//! Text reporter implementation

use crate::domain::{DuplicateGroup, ReportError, Reporter, ScanResult};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

pub struct TextReporter {
    output_path: Option<std::path::PathBuf>,
}

impl TextReporter {
    pub fn new() -> Self {
        Self { output_path: None }
    }

    pub fn with_output_path(mut self, path: std::path::PathBuf) -> Self {
        self.output_path = Some(path);
        self
    }
}

impl Default for TextReporter {
    fn default() -> Self {
        Self::new()
    }
}

impl Reporter for TextReporter {
    fn report(&self, result: &ScanResult) -> Result<String, ReportError> {
        let mut output = String::new();

        if result.duplicate_groups.is_empty() {
            output.push_str("No se encontraron archivos duplicados.\n");
        } else {
            output.push_str(&format!(
                "=== DUPLICADOS ({} grupos) ===\n\n",
                result.duplicate_groups.len()
            ));

            for group in &result.duplicate_groups {
                output.push_str(&group.format_text());
                output.push('\n');
            }

            output.push_str(&format!(
                "Espacio desperdiciado total: {}\n",
                format_size(result.total_wasted_space)
            ));
        }

        output.push_str(&format!("Tiempo: {:.2?}\n", result.elapsed));

        Ok(output)
    }

    fn save(&self, content: &str, path: &Path) -> Result<(), ReportError> {
        let file = File::create(path).map_err(|e| ReportError::Io(e))?;
        let mut writer = BufWriter::new(file);
        writer.write_all(content.as_bytes()).map_err(|e| ReportError::Io(e))?;
        writer.flush().map_err(|e| ReportError::Io(e))?;
        Ok(())
    }
}

impl DuplicateGroup {
    fn format_text(&self) -> String {
        let size_str = format_size(self.size);
        let wasted_str = format_size(self.wasted_space);

        format!(
            "[{}] tamano: {} | {} copias | desperdicio: {}\n{}",
            &self.hash[..12.min(self.hash.len())],
            size_str,
            self.count,
            wasted_str,
            self.files
                .iter()
                .map(|f| format!("    {}", f.path.display()))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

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
    use crate::domain::{DuplicateGroup, FileInfo, ScanResult};
    use std::path::PathBuf;

    #[test]
    fn test_text_reporter_no_duplicates() {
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
                FileInfo::new(PathBuf::from("/a.txt"), 100),
                FileInfo::new(PathBuf::from("/b.txt"), 100),
            ],
        );
        result.add_group(group);

        let output = reporter.report(&result).unwrap();

        assert!(output.contains("DUPLICADOS"));
        assert!(output.contains("100 bytes"));
        assert!(output.contains("2 copias"));
        assert!(output.contains("/a.txt"));
        assert!(output.contains("/b.txt"));
    }

    #[test]
    fn test_text_reporter_save() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let output_path = temp_dir.path().join("report.txt");
        let reporter = TextReporter::new().with_output_path(output_path.clone());

        let content = "test report content";
        reporter.save(content, &output_path).unwrap();

        let saved = std::fs::read_to_string(&output_path).unwrap();
        assert_eq!(saved, content);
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