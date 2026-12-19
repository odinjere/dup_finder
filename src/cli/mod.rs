//! CLI layer - Composition root, argument parsing, wiring

use crate::application::{CleanupDuplicatesUseCase, ScanDuplicatesUseCase};
use crate::domain::{Cleaner, Reporter, ScanConfig};
use crate::infrastructure::{FsScanner, JsonReporter, Sha256Hasher, TextReporter, DryRunCleaner, InteractiveCleaner};
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// CLI arguments
#[derive(Parser, Debug)]
#[command(name = "dup_finder", version, about = "Find and clean duplicate files")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Scan for duplicates
    Scan(ScanArgs),

    /// Clean up duplicates interactively
    Clean(CleanArgs),
}

#[derive(Parser, Debug)]
pub struct ScanArgs {
    /// Root directory to scan (default: current dir)
    #[arg(short, long, default_value = ".")]
    pub dir: PathBuf,

    /// Minimum file size in MB (default: 0)
    #[arg(short, long, default_value = "0")]
    pub min_size: u64,

    /// Output format: text, json
    #[arg(short, long, default_value = "text")]
    pub format: OutputFormat,

    /// Output file path (default: auto-generated in scan dir)
    #[arg(short, long)]
    pub output: Option<PathBuf>,

    /// Dry run - don't save output file
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Parser, Debug)]
pub struct CleanArgs {
    /// Input report file (from previous scan)
    #[arg(short, long)]
    pub input: PathBuf,

    /// Dry run - show what would be deleted
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(ValueEnum, Clone, Debug)]
pub enum OutputFormat {
    Text,
    Json,
}

/// Run the CLI application
pub fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Commands::Scan(args) => run_scan(args),
        Commands::Clean(args) => run_clean(args),
    }
}

fn run_scan(args: ScanArgs) -> Result<(), Box<dyn std::error::Error>> {
    // Setup config
    let config = ScanConfig::new(args.dir.clone()).with_min_size(args.min_size);

    // Wire dependencies (Composition Root)
    let scanner = FsScanner::new();
    let hasher = Sha256Hasher::new();
    let reporter: Box<dyn Reporter> = match args.format {
        OutputFormat::Text => Box::new(TextReporter::new()),
        OutputFormat::Json => Box::new(JsonReporter::new()),
    };

    // Execute use case
    let use_case = ScanDuplicatesUseCase::new(scanner, hasher, reporter);
    let result = use_case.execute(&config)?;

    // Generate report
    let report = use_case.generate_report(&result)?;

    // Print to stdout
    println!("{}", report);

    // Save to file if requested
    if !args.dry_run {
        let output_path = args.output.unwrap_or_else(|| {
            let folder_name = args.dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("raiz");
            args.dir.join(format!("duplicados_bajo_raiz_{}.txt", folder_name))
        });

        let file_reporter: Box<dyn Reporter> = match args.format {
            OutputFormat::Text => Box::new(TextReporter::new().with_output_path(output_path.clone())),
            OutputFormat::Json => Box::new(JsonReporter::new().with_output_path(output_path.clone())),
        };

        file_reporter.save(&report, &output_path)?;
        println!("Resultado guardado en: {}", output_path.display());
    }

    Ok(())
}

fn run_clean(args: CleanArgs) -> Result<(), Box<dyn std::error::Error>> {
    // Parse input file to get duplicate groups
    let content = std::fs::read_to_string(&args.input)?;
    let groups = parse_report(&content)?;

    let cleaner: Box<dyn Cleaner> = if args.dry_run {
        Box::new(DryRunCleaner::new())
    } else {
        Box::new(InteractiveCleaner::new())
    };
    let use_case = CleanupDuplicatesUseCase::new(cleaner);

    if args.dry_run {
        let to_delete = use_case.dry_run(&groups);
        println!("Se eliminarían {} archivos:", to_delete.len());
        for file in to_delete {
            println!("  {}", file.path.display());
        }
    } else {
        let deleted = use_case.interactive(&groups)?;
        println!("Eliminados {} archivos", deleted);
    }

    Ok(())
}

/// Parse text report back to duplicate groups
fn parse_report(content: &str) -> Result<Vec<crate::domain::DuplicateGroup>, Box<dyn std::error::Error>> {
    use crate::domain::{DuplicateGroup, FileInfo};
    use std::path::PathBuf;

    let mut groups = Vec::new();
    let mut current_header = String::new();
    let mut current_paths = Vec::new();

    for line in content.lines() {
        if line.starts_with('[') && line.contains("tamano:") {
            // Save previous group
            if !current_paths.is_empty() {
                let files: Vec<FileInfo> = current_paths
                    .iter()
                    .map(|p: &String| FileInfo::new(PathBuf::from(p.trim()), 0))
                    .collect();
                groups.push(DuplicateGroup::new(current_header.clone(), files));
                current_paths.clear();
            }
            current_header = line.to_string();
        } else if line.starts_with("    ") && !line.trim().is_empty() {
            current_paths.push(line.trim().to_string());
        }
    }

    // Last group
    if !current_paths.is_empty() {
        let files: Vec<FileInfo> = current_paths
            .iter()
            .map(|p: &String| FileInfo::new(PathBuf::from(p.trim()), 0))
            .collect();
        groups.push(DuplicateGroup::new(current_header, files));
    }

    Ok(groups)
}