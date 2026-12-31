mod cadir;
mod pipeline;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use pipeline::{extract_with_cadmpeg, generate_cadquery, validate_generated};

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Extract Fusion F3D designs with cadmpeg and generate parametric CadQuery models"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Path to the cadmpeg executable
    #[arg(long, global = true, default_value = "cadmpeg")]
    cadmpeg: PathBuf,

    /// Python executable with CadQuery installed
    #[arg(long, global = true, default_value = "python3")]
    python: PathBuf,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Extract STEP geometry and CADIR design data from Fusion files
    Extract {
        /// Fusion .f3d file or a directory searched recursively
        input: PathBuf,
        /// Extraction output directory
        workdir: PathBuf,
        /// Re-run cadmpeg even when output files already exist
        #[arg(long)]
        force: bool,
    },
    /// Generate parametric CadQuery scripts from CADIR JSON
    Generate {
        /// CADIR .json file or a directory searched recursively
        cadir_input: PathBuf,
        /// CadQuery output directory
        output: PathBuf,
        /// Overwrite existing generated files
        #[arg(long)]
        force: bool,
    },
    /// Validate generated CadQuery solids against reference STEP files
    Validate {
        /// Directory containing generated CadQuery scripts
        generated: PathBuf,
        /// Reference STEP file or a directory searched recursively
        reference_root: PathBuf,
        /// Write the aggregate JSON validation report to this path
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Run extraction, generation, and validation in one command
    All {
        /// Fusion .f3d file or a directory searched recursively
        input: PathBuf,
        /// Extraction output directory
        workdir: PathBuf,
        /// CadQuery output directory
        output: PathBuf,
        /// Reference STEP root; defaults to <WORKDIR>/step
        #[arg(long)]
        reference_root: Option<PathBuf>,
        /// Write the aggregate JSON validation report to this path
        #[arg(long)]
        report: Option<PathBuf>,
        /// Re-run extraction and overwrite generated files
        #[arg(long)]
        force: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let summary = match &cli.command {
        Commands::Extract {
            input,
            workdir,
            force,
        } => extract_with_cadmpeg(input, workdir, &cli.cadmpeg, *force)?,
        Commands::Generate {
            cadir_input,
            output,
            force,
        } => generate_cadquery(cadir_input, output, *force)?,
        Commands::Validate {
            generated,
            reference_root,
            report,
        } => validate_generated(generated, reference_root, &cli.python, report.as_deref())?,
        Commands::All {
            input,
            workdir,
            output,
            reference_root,
            report,
            force,
        } => {
            let extraction = extract_with_cadmpeg(input, workdir, &cli.cadmpeg, *force)?;
            print_summary(&extraction);
            let generation = generate_cadquery(&workdir.join("cadir"), output, *force)?;
            print_summary(&generation);
            let references = reference_root
                .clone()
                .unwrap_or_else(|| workdir.join("step"));
            validate_generated(output, &references, &cli.python, report.as_deref())?
        }
    };
    print_summary(&summary);
    Ok(())
}

fn print_summary(summary: &pipeline::PipelineSummary) {
    eprintln!(
        "{}: processed {} input(s), wrote/validated {} output(s)",
        summary.action,
        summary.inputs,
        summary.outputs.len()
    );
}
