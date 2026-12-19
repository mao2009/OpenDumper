//! CLI argument model.
//!
//! The command set mirrors the planned Application API. Commands that exist
//! only as design stubs fail with `NOT_IMPLEMENTED`; they never pretend to
//! have done work.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Output format of an image written by `dump` or `convert`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ImageFormat {
    /// Raw tracks plus a CUE sheet.
    BinCue,
    /// MAME Compressed Hunks of Data.
    Chd,
}

/// Command-line interface.
#[derive(Debug, Parser)]
#[command(
    name = "opendumper",
    version,
    about = "Optical disc dumping, verification and preservation",
    propagate_version = true
)]
pub struct Cli {
    /// Emit machine-readable JSON instead of human text.
    #[arg(long, global = true)]
    pub json: bool,
    /// Subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// Top-level commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check the local environment and report limitations.
    Doctor,
    /// List optical drives visible to the operating system.
    Drives,
    /// Inspect a drive and its inserted media.
    Inspect(InspectArgs),
    /// Identify inserted media without dumping it.
    Identify(SourceArgs),
    /// Show what a dump would do without writing data.
    Plan(PlanArgs),
    /// Read media and write one or more image formats.
    Dump(DumpArgs),
    /// Show the status of a job.
    Status(JobArgs),
    /// Request cancellation of a job.
    Cancel(JobArgs),
    /// Resume an interrupted job.
    Resume(JobArgs),
    /// Verify an existing image.
    Verify(ImageArgs),
    /// Compare two images or dump reports.
    Compare(CompareArgs),
    /// Convert an existing image to another format.
    Convert(ConvertArgs),
    /// Render a saved job report.
    Report(JobArgs),
    /// MCP server operations.
    Mcp(McpArgs),
}

/// Arguments selecting a drive.
#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Device path, for example /dev/sr0.
    #[arg(long, default_value = "/dev/sr0")]
    pub drive: PathBuf,
}

/// Arguments selecting a media source.
#[derive(Debug, Args)]
pub struct SourceArgs {
    /// Drive device path or image file.
    #[arg(long, default_value = "/dev/sr0")]
    pub source: PathBuf,
}

/// Arguments for a dry-run plan.
#[derive(Debug, Args)]
pub struct PlanArgs {
    /// Drive device path.
    #[arg(long, default_value = "/dev/sr0")]
    pub drive: PathBuf,
}

/// Arguments for a dump.
#[derive(Debug, Args)]
pub struct DumpArgs {
    /// Drive device path.
    #[arg(long, default_value = "/dev/sr0")]
    pub drive: PathBuf,
    /// Image format(s) to write. May be repeated in a later phase.
    #[arg(long, value_enum, default_value_t = ImageFormat::BinCue)]
    pub format: ImageFormat,
    /// Output directory or file (not implemented yet; will refuse to overwrite existing data).
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// Arguments referencing a job.
#[derive(Debug, Args)]
pub struct JobArgs {
    /// Job identifier.
    pub job_id: String,
}

/// Arguments referencing an image.
#[derive(Debug, Args)]
pub struct ImageArgs {
    /// Image or CUE sheet path.
    pub image: PathBuf,
}

/// Arguments for comparing two inputs.
#[derive(Debug, Args)]
pub struct CompareArgs {
    /// First image or report.
    pub left: PathBuf,
    /// Second image or report.
    pub right: PathBuf,
}

/// Arguments for format conversion.
#[derive(Debug, Args)]
pub struct ConvertArgs {
    /// Existing image or CUE sheet path.
    pub image: PathBuf,
    /// Target format.
    #[arg(long, value_enum)]
    pub format: ImageFormat,
    /// Output path (not implemented yet; will refuse to overwrite existing data).
    #[arg(long)]
    pub output: Option<PathBuf>,
}

/// MCP subcommands.
#[derive(Debug, Args)]
pub struct McpArgs {
    /// MCP operation.
    #[command(subcommand)]
    pub command: McpCommand,
}

/// MCP operations.
#[derive(Debug, Subcommand)]
pub enum McpCommand {
    /// Serve MCP over stdio.
    Serve,
}
