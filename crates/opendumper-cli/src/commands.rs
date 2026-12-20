//! Command dispatch and exit-code mapping.

use opendumper_app::{
    AppService, CheckStatus, DiscDumper, DumpFormat, DumpOptions, DumpProgress, DumpRequest,
    ExecutablePolicy, FileImage, OutputPolicy, identify, unavailable,
};
use opendumper_core::{ErrorCode, OpenDumperError};
use opendumper_platform_linux::LinuxDriveEnumerator;
use opendumper_platform_linux::cdrdao::{CdrdaoDumper, analyze_cue, analyze_toc, detect_toc2cue};

use crate::cli::{Cli, Command, DumpArgs, ImageFormat, InspectArgs};
use crate::output;

/// Process exit codes. These are part of the CLI contract.
pub const EXIT_INTERNAL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_UNSUPPORTED: i32 = 3;
pub const EXIT_ENVIRONMENT: i32 = 4;

/// Map a structured error to a stable exit code.
#[must_use]
pub const fn exit_code(error: &OpenDumperError) -> i32 {
    match error.code() {
        ErrorCode::InvalidArgument => EXIT_USAGE,
        ErrorCode::Unsupported | ErrorCode::NotImplemented => EXIT_UNSUPPORTED,
        ErrorCode::DeviceUnavailable | ErrorCode::PermissionDenied | ErrorCode::Io => {
            EXIT_ENVIRONMENT
        }
        ErrorCode::Internal => EXIT_INTERNAL,
    }
}

fn format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::BinToc => "bin-toc",
        ImageFormat::BinCue => "bin-cue",
        ImageFormat::Chd => "chd",
    }
}

fn print_progress(event: &DumpProgress) {
    match event {
        DumpProgress::Started { backend, drive } => {
            eprintln!("{backend}: dumping {} ...", drive.display());
        }
        DumpProgress::BackendFinished { succeeded } => {
            eprintln!("backend finished (reported success: {succeeded})");
        }
        DumpProgress::ArtifactValidated {
            track_count,
            data_bytes,
        } => {
            eprintln!("artifact validated: {track_count} track(s), {data_bytes} bytes");
        }
        DumpProgress::CueValidated { path } => {
            eprintln!("cue validated: {}", path.display());
        }
        DumpProgress::Committed { path } => {
            eprintln!("committed: {}", path.display());
        }
    }
}

fn print_dump_result(result: &opendumper_app::DumpResult) {
    println!("backend:   {} {}", result.backend, result.backend_version);
    if let Some(toc) = &result.toc_path {
        println!("toc:       {}", toc.display());
    }
    println!("data:      {}", result.data_path.display());
    println!("tracks:    {}", result.track_count);
    println!("bytes:     {}", result.data_bytes);
    println!("sha256:    {}", result.data_sha256);
    println!("quality:   {}", result.quality.as_str());
    println!("platform:  {}", result.identification.platform().as_str());
    println!("media:     {}", result.identification.media_type().as_str());
    println!("identified:{}", result.identification.status().as_str());
    for limitation in &result.limitations {
        println!("limitation: {limitation}");
    }
}

fn run_dump(cli: &Cli, args: &DumpArgs) -> Result<i32, OpenDumperError> {
    let format = match args.format {
        ImageFormat::BinToc => DumpFormat::BinToc,
        ImageFormat::BinCue => DumpFormat::BinCue,
        ImageFormat::Chd => {
            let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
            service.not_implemented(&format!("dump --format {}", format_name(args.format)))?;
            return Ok(0);
        }
    };
    let output = args.output.clone().ok_or_else(|| {
        OpenDumperError::new(ErrorCode::InvalidArgument, "dump requires --output")
    })?;
    if args.timeout_seconds == 0 || args.timeout_seconds > 86_400 {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "--timeout-seconds must be between 1 and 86400",
        ));
    }
    let roots = if args.allow_root.is_empty() {
        vec![std::env::current_dir().map_err(OpenDumperError::from)?]
    } else {
        args.allow_root.clone()
    };
    let policy = OutputPolicy::new(roots);
    let mut dumper = CdrdaoDumper::detect(args.cdrdao.as_deref())?;
    if format == DumpFormat::BinCue {
        let path = detect_toc2cue(args.toc2cue.as_deref())?;
        let executable = ExecutablePolicy::new([path.clone()]).resolve(&path)?;
        dumper = dumper.with_toc2cue(executable);
    }
    let mut options = DumpOptions::new()
        .with_subchannel(args.subchannel)
        .with_timeout(std::time::Duration::from_secs(args.timeout_seconds));
    if let Some(speed) = args.read_speed {
        options = options.with_read_speed(speed);
    }
    let request = DumpRequest::new(&args.drive, output)
        .with_options(options)
        .with_format(format);
    let mut progress = |event: DumpProgress| {
        if !cli.json {
            print_progress(&event);
        }
    };
    let result = dumper.dump(&request, &policy, &mut progress)?;
    if cli.json {
        println!(
            "{}",
            output::success_json(&result).map_err(|error| internal(&error))?
        );
    } else {
        print_dump_result(&result);
    }
    Ok(0)
}

fn internal(error: &serde_json::Error) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::Internal, error.to_string())
}

fn print_identification(identification: &opendumper_app::Identification) {
    println!("platform:  {}", identification.platform().as_str());
    println!("media:     {}", identification.media_type().as_str());
    println!("status:    {}", identification.status().as_str());
    println!("detector:  {}", identification.detector_version());
    for evidence in identification.evidence() {
        println!("evidence:  {}: {}", evidence.detector(), evidence.detail());
    }
}

fn run_inspect(cli: &Cli, args: &InspectArgs) -> Result<i32, OpenDumperError> {
    if let Some(input) = &args.input {
        let path = if input.is_dir() {
            let toc = input.join("disc.toc");
            if toc.exists() {
                toc
            } else {
                input.join("disc.cue")
            }
        } else {
            input.clone()
        };
        let analysis = if path.extension().is_some_and(|extension| extension == "cue") {
            analyze_cue(&path)?
        } else {
            analyze_toc(&path)?
        };
        let identification = if let Some(data_file) = &analysis.data_file {
            let mut image = FileImage::open(data_file)?;
            identify(
                &mut image,
                analysis.data_track.as_ref(),
                analysis.media_type,
            )
        } else {
            unavailable(analysis.media_type, "TOC has no data file")
        };
        if cli.json {
            println!(
                "{}",
                output::success_json(&identification).map_err(|error| internal(&error))?
            );
        } else {
            print_identification(&identification);
        }
        return Ok(0);
    }
    if args.drive.is_some() {
        let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
        service.not_implemented("inspect --drive")?;
        return Ok(0);
    }
    Err(OpenDumperError::new(
        ErrorCode::InvalidArgument,
        "inspect requires --input or --drive",
    ))
}

/// Run one CLI invocation and return the process exit code.
///
/// Output is fully rendered here so that a command can report a non-zero exit
/// code with exactly one machine-readable document. Errors that were not
/// rendered are printed by `main`.
///
/// # Errors
///
/// Returns the structured error of an operation that has no rendered output.
pub fn run(cli: &Cli) -> Result<i32, OpenDumperError> {
    let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
    match &cli.command {
        Command::Doctor => {
            let report = service.doctor();
            let failure = report
                .checks
                .iter()
                .find(|check| check.status == CheckStatus::Fail);
            if cli.json {
                match failure {
                    Some(check) => {
                        let error = OpenDumperError::new(
                            check.code.unwrap_or(ErrorCode::Internal),
                            format!("environment check failed: {}", check.id),
                        );
                        println!(
                            "{}",
                            output::error_json_with_data(&error, Some(&report))
                                .map_err(|error| internal(&error))?
                        );
                        return Ok(exit_code(&error));
                    }
                    None => {
                        println!(
                            "{}",
                            output::success_json(&report).map_err(|error| internal(&error))?
                        );
                    }
                }
            } else {
                output::doctor_human(&report);
            }
            match failure {
                Some(check) => Ok(exit_code(&OpenDumperError::new(
                    check.code.unwrap_or(ErrorCode::Internal),
                    "environment check failed",
                ))),
                None => Ok(0),
            }
        }
        Command::Drives => {
            let drives = service.drives()?;
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&drives).map_err(|error| internal(&error))?
                );
            } else {
                output::drives_human(&drives);
            }
            Ok(0)
        }
        Command::Dump(args) => run_dump(cli, args),
        Command::Inspect(args) => run_inspect(cli, args),
        Command::Identify(_) => service.not_implemented("identify").map(|()| 0),
        Command::Plan(_) => service.not_implemented("plan").map(|()| 0),
        Command::Status(_) => service.not_implemented("status").map(|()| 0),
        Command::Cancel(_) => service.not_implemented("cancel").map(|()| 0),
        Command::Resume(_) => service.not_implemented("resume").map(|()| 0),
        Command::Verify(_) => service.not_implemented("verify").map(|()| 0),
        Command::Compare(_) => service.not_implemented("compare").map(|()| 0),
        Command::Convert(_) => service.not_implemented("convert").map(|()| 0),
        Command::Report(_) => service.not_implemented("report").map(|()| 0),
        Command::Mcp(_) => service.not_implemented("mcp serve").map(|()| 0),
    }
}
