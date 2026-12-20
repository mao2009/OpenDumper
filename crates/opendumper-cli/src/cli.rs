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
    /// Raw data file plus a cdrdao TOC sheet.
    BinToc,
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
    #[arg(long, conflicts_with = "input")]
    pub drive: Option<PathBuf>,
    /// Existing BIN/TOC dump or its directory.
    #[arg(long)]
    pub input: Option<PathBuf>,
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
    /// Image format to write (bin-toc, bin-cue; chd is not implemented).
    #[arg(long, value_enum, default_value_t = ImageFormat::BinToc)]
    pub format: ImageFormat,
    /// Output directory (must not exist).
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Trusted root(s) the output must be inside. Defaults to the current directory.
    #[arg(long = "allow-root", value_name = "PATH")]
    pub allow_root: Vec<PathBuf>,
    /// Ask the drive for R-W subchannel data.
    #[arg(long)]
    pub subchannel: bool,
    /// Read speed passed to the backend.
    #[arg(long)]
    pub read_speed: Option<u16>,
    /// Backend timeout in seconds.
    #[arg(long, default_value_t = 1800)]
    pub timeout_seconds: u64,
    /// Explicit cdrdao executable. Detected on PATH when omitted.
    #[arg(long)]
    pub cdrdao: Option<PathBuf>,
    /// Explicit toc2cue executable for CUE output. Detected on PATH when omitted.
    #[arg(long)]
    pub toc2cue: Option<PathBuf>,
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
