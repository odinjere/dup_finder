//! Integration tests for dup_finder - Safety net before refactoring
//! Tests the current CLI behavior end-to-end

use assert_cmd::Command;
use predicates::prelude::*;
use serial_test::serial;
use std::fs;
use std::io::Write;
use tempfile::TempDir;

/// Helper to create test files with specific content
fn create_file(dir: &TempDir, name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    let mut file = fs::File::create(&path).unwrap();
    file.write_all(content).unwrap();
    path
}

/// Helper to create a directory structure with duplicate files
fn setup_duplicates(dir: &TempDir) -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();

    // Group 1: Two identical files (same content, same size)
    paths.push(create_file(dir, "dup1_a.txt", b"contenido identico"));
    paths.push(create_file(dir, "dup1_b.txt", b"contenido identico"));

    // Group 2: Three identical files
    paths.push(create_file(dir, "dup2_a.dat", b"otro contenido duplicado"));
    paths.push(create_file(dir, "dup2_b.dat", b"otro contenido duplicado"));
    paths.push(create_file(dir, "dup2_c.dat", b"otro contenido duplicado"));

    // Unique files (should NOT appear in duplicates)
    paths.push(create_file(dir, "unique1.txt", b"unico uno"));
    paths.push(create_file(dir, "unique2.txt", b"unico dos"));

    // Empty file (should be ignored by current implementation)
    paths.push(create_file(dir, "empty.txt", b""));

    // Subdirectory with duplicates
    let subdir = dir.path().join("subdir");
    fs::create_dir(&subdir).unwrap();
    paths.push(create_file(dir, "subdir/dup3_a.txt", b"en subdirectorio"));
    paths.push(create_file(dir, "subdir/dup3_b.txt", b"en subdirectorio"));

    paths
}

#[test]
#[serial]
fn test_basic_duplicate_detection() {
    let temp_dir = TempDir::new().unwrap();
    setup_duplicates(&temp_dir);

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("DUPLICADOS"))
        .stdout(predicate::str::contains("dup1_a.txt"))
        .stdout(predicate::str::contains("dup1_b.txt"))
        .stdout(predicate::str::contains("dup2_a.dat"))
        .stdout(predicate::str::contains("dup2_b.dat"))
        .stdout(predicate::str::contains("dup2_c.dat"))
        .stdout(predicate::str::contains("subdir/dup3_a.txt"))
        .stdout(predicate::str::contains("subdir/dup3_b.txt"))
        // Unique files should NOT appear
        .stdout(predicate::str::contains("unique1.txt").not())
        .stdout(predicate::str::contains("unique2.txt").not())
        // Empty file should NOT appear
        .stdout(predicate::str::contains("empty.txt").not());
}

#[test]
#[serial]
fn test_output_file_created() {
    let temp_dir = TempDir::new().unwrap();
    setup_duplicates(&temp_dir);

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success();

    // Check output file was created
    let output_files: Vec<_> = fs::read_dir(temp_dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("duplicados_bajo_raiz_"))
        .collect();

    assert_eq!(output_files.len(), 1, "Should create exactly one output file");

    let output_path = output_files[0].path();
    let content = fs::read_to_string(&output_path).unwrap();

    assert!(content.contains("DUPLICADOS"));
    assert!(content.contains("dup1_a.txt"));
    assert!(content.contains("dup2_a.dat"));
}

#[test]
#[serial]
fn test_min_size_filter() {
    let temp_dir = TempDir::new().unwrap();

    // Create files of different sizes
    create_file(&temp_dir, "small.txt", b"small"); // 5 bytes
    create_file(&temp_dir, "small_dup.txt", b"small"); // 5 bytes
    create_file(&temp_dir, "large.txt", &vec![b'x'; 2 * 1024 * 1024]); // 2 MB
    create_file(&temp_dir, "large_dup.txt", &vec![b'x'; 2 * 1024 * 1024]); // 2 MB

    // Min size 1 MB - should only find large duplicates
    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("large.txt"))
        .stdout(predicate::str::contains("large_dup.txt"))
        .stdout(predicate::str::contains("small.txt").not())
        .stdout(predicate::str::contains("small_dup.txt").not());
}

#[test]
#[serial]
fn test_no_duplicates_found() {
    let temp_dir = TempDir::new().unwrap();

    create_file(&temp_dir, "file1.txt", b"contenido uno");
    create_file(&temp_dir, "file2.txt", b"contenido dos");
    create_file(&temp_dir, "file3.txt", b"contenido tres");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("No se encontraron archivos duplicados"));
}

#[test]
#[serial]
fn test_symlinks_ignored() {
    let temp_dir = TempDir::new().unwrap();

    let original = create_file(&temp_dir, "original.txt", b"contenido");
    create_file(&temp_dir, "dup.txt", b"contenido");

    // Create symlink to original (should be ignored to avoid cycles)
    let symlink_path = temp_dir.path().join("symlink.txt");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&original, &symlink_path).unwrap();

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("original.txt"))
        .stdout(predicate::str::contains("dup.txt"))
        .stdout(predicate::str::contains("symlink.txt").not());
}

#[test]
#[serial]
fn test_output_format_structure() {
    let temp_dir = TempDir::new().unwrap();

    create_file(&temp_dir, "a.txt", b"same");
    create_file(&temp_dir, "b.txt", b"same");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success();

    // Read output file and verify structure
    let output_files: Vec<_> = fs::read_dir(temp_dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("duplicados_bajo_raiz_"))
        .collect();

    let content = fs::read_to_string(output_files[0].path()).unwrap();

    // Check format: [hash] tamano: X | N copias | desperdicio: Y
    assert!(regex::Regex::new(r"\[[a-f0-9]{12}\] tamano: .* \| \d+ copias \| desperdicio: ").unwrap().is_match(&content));

    // Check file listing format: 4 spaces + path
    assert!(content.contains("    "));
}

#[test]
#[serial]
fn test_wasted_space_calculation() {
    let temp_dir = TempDir::new().unwrap();

    // 100 bytes file, 3 copies = 200 bytes wasted
    create_file(&temp_dir, "waste1.txt", &vec![b'x'; 100]);
    create_file(&temp_dir, "waste2.txt", &vec![b'x'; 100]);
    create_file(&temp_dir, "waste3.txt", &vec![b'x'; 100]);

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("desperdicio: 200 bytes"));
}

#[test]
#[serial]
fn test_execution_time_reported() {
    let temp_dir = TempDir::new().unwrap();
    create_file(&temp_dir, "a.txt", b"x");
    create_file(&temp_dir, "b.txt", b"x");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Tiempo:"));
}

#[test]
#[serial]
fn test_permission_denied_handling() {
    let temp_dir = TempDir::new().unwrap();

    // Create a directory we can't read
    let no_access = temp_dir.path().join("no_access");
    fs::create_dir(&no_access).unwrap();
    create_file(&temp_dir, "no_access/inside.txt", b"hidden");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&no_access).unwrap().permissions();
        perms.set_mode(0o000);
        fs::set_permissions(&no_access, perms).unwrap();
    }

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success(); // Should not crash, just skip with error message

    #[cfg(unix)]
    {
        // Restore permissions for cleanup
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&no_access).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&no_access, perms).unwrap();
    }
}

#[test]
#[serial]
fn test_large_file_hashing() {
    let temp_dir = TempDir::new().unwrap();

    // 10 MB file - tests streaming hash (64KB buffer)
    let large_content = vec![b'x'; 10 * 1024 * 1024];
    create_file(&temp_dir, "large1.bin", &large_content);
    create_file(&temp_dir, "large2.bin", &large_content);

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("large1.bin"))
        .stdout(predicate::str::contains("large2.bin"))
        .stdout(predicate::str::contains("10.00 MB"));
}

#[test]
#[serial]
fn test_unicode_filenames() {
    let temp_dir = TempDir::new().unwrap();

    create_file(&temp_dir, "archivo_ñ.txt", b"contenido");
    create_file(&temp_dir, "archivo_ñ_dup.txt", b"contenido");
    create_file(&temp_dir, "файл.txt", b"contenido");
    create_file(&temp_dir, "文件.txt", b"contenido");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("archivo_ñ.txt"))
        .stdout(predicate::str::contains("файл.txt"))
        .stdout(predicate::str::contains("文件.txt"));
}

#[test]
#[serial]
fn test_single_file_no_duplicate() {
    let temp_dir = TempDir::new().unwrap();
    create_file(&temp_dir, "solo.txt", b"unico");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("No se encontraron archivos duplicados"));
}

#[test]
#[serial]
fn test_many_duplicates_sorting_by_size_desc() {
    let temp_dir = TempDir::new().unwrap();

    // Small duplicates (100 bytes)
    create_file(&temp_dir, "small_a.txt", &vec![b's'; 100]);
    create_file(&temp_dir, "small_b.txt", &vec![b's'; 100]);

    // Large duplicates (1 MB)
    create_file(&temp_dir, "large_a.txt", &vec![b'l'; 1024 * 1024]);
    create_file(&temp_dir, "large_b.txt", &vec![b'l'; 1024 * 1024]);

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    let output = cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .output()
        .unwrap();

    let stdout = String::from_utf8_lossy(&output.stdout);

    // Large duplicates should appear FIRST (sorted by size desc)
    let large_pos = stdout.find("large_a.txt").unwrap();
    let small_pos = stdout.find("small_a.txt").unwrap();

    assert!(large_pos < small_pos, "Large duplicates should appear before small ones");
}

#[test]
#[serial]
fn test_json_output_format() {
    let temp_dir = TempDir::new().unwrap();
    create_file(&temp_dir, "a.txt", b"same");
    create_file(&temp_dir, "b.txt", b"same");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0", "--format", "json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("total_files_scanned"))
        .stdout(predicate::str::contains("duplicate_groups"))
        .stdout(predicate::str::contains("a.txt"));
}

#[test]
#[serial]
fn test_dry_run_no_output_file() {
    let temp_dir = TempDir::new().unwrap();
    create_file(&temp_dir, "a.txt", b"same");
    create_file(&temp_dir, "b.txt", b"same");

    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("DUPLICADOS"));

    // No output file should be created
    let output_files: Vec<_> = fs::read_dir(temp_dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("duplicados_bajo_raiz_"))
        .collect();

    assert_eq!(output_files.len(), 0, "Should not create output file with --dry-run");
}

#[test]
#[serial]
fn test_clean_dry_run() {
    let temp_dir = TempDir::new().unwrap();
    create_file(&temp_dir, "a.txt", b"same");
    create_file(&temp_dir, "b.txt", b"same");

    // First run scan to generate report
    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["scan", "--dir", ".", "--min-size", "0"])
        .assert()
        .success();

    // Find the output file
    let output_files: Vec<_> = fs::read_dir(temp_dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("duplicados_bajo_raiz_"))
        .collect();

    let report_path = output_files[0].path();

    // Run clean with --dry-run
    let mut cmd = Command::cargo_bin("dup_finder").unwrap();
    cmd.current_dir(temp_dir.path())
        .args(["clean", "--input", &report_path.to_string_lossy(), "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Se eliminarían 1 archivos"));
}