//! Command dispatch and exit-code mapping.

use opendumper_app::process::CancelToken;
use opendumper_app::zmd;
use opendumper_app::{
    AppService, CheckStatus, DiscDumper, DumpFormat, DumpOptions, DumpProgress, DumpRequest,
    ExecutablePolicy, FileImage, OutputPolicy, identify, plan_output, unavailable,
};
use opendumper_core::{ErrorCode, OpenDumperError};
use opendumper_platform_linux::LinuxDriveEnumerator;
use opendumper_platform_linux::cdrdao::{CdrdaoDumper, analyze_cue, analyze_toc, detect_toc2cue};
use opendumper_platform_linux::chd;

use crate::cli::{
    ArchiveCommand, ArchivePackageArgs, Cli, Command, ConvertArgs, DumpArgs, ImageFormat,
    InspectArgs,
};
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
        ImageFormat::Zmd => "zmd",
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

fn dump_options(args: &DumpArgs) -> DumpOptions {
    let mut options = DumpOptions::new()
        .with_subchannel(args.subchannel)
        .with_timeout(std::time::Duration::from_secs(args.timeout_seconds));
    if let Some(speed) = args.read_speed {
        options = options.with_read_speed(speed);
    }
    options
}

fn run_dump_chd(
    cli: &Cli,
    args: &DumpArgs,
    output: &std::path::Path,
    policy: &OutputPolicy,
) -> Result<i32, OpenDumperError> {
    let _toc2cue = detect_toc2cue(args.toc2cue.as_deref())?;
    let out_name = output.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        OpenDumperError::new(ErrorCode::InvalidArgument, "output has no file name")
    })?;
    let parent = output.parent().unwrap_or_else(|| std::path::Path::new("."));
    let intermediate = parent.join(format!(".{out_name}.toc-intermediate"));
    let final_request =
        opendumper_app::OutputRequest::new(output, opendumper_app::OutputKind::File);
    let _ = plan_output(&final_request, policy)?;
    if intermediate.exists() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "intermediate dump directory already exists; remove it or choose a different output",
        ));
    }

    let dumper = CdrdaoDumper::detect(args.cdrdao.as_deref())?;
    let request = DumpRequest::new(&args.drive, &intermediate)
        .with_options(dump_options(args))
        .with_format(DumpFormat::BinToc);
    let mut progress = |event: DumpProgress| {
        if !cli.json {
            print_progress(&event);
        }
    };
    let dump_result = dumper.dump(&request, policy, &mut progress)?;
    let toc_path = intermediate.join("disc.toc");
    let chd_result = chd::create_chd_from_image(&toc_path, output, policy, args.toc2cue.as_deref());
    let mut result = preserve_intermediate_on_chd_failure(&intermediate, chd_result)?;
    result.limitations.insert(
        0,
        format!(
            "source dump: cdrdao {} produced TOC/BIN ({} track(s), {} bytes, sha256 {}) before CHD conversion",
            dump_result.backend_version,
            dump_result.track_count,
            dump_result.data_bytes,
            dump_result.data_sha256
        ),
    );
    result.limitations.push(format!(
        "dump quality was {} (not VERIFIED); CHD preserves dumped data only as read",
        dump_result.quality.as_str()
    ));
    if cli.json {
        println!(
            "{}",
            output::success_json(&result).map_err(|error| internal(&error))?
        );
    } else {
        print_conversion_result(&result);
    }
    Ok(0)
}

fn preserve_intermediate_on_chd_failure(
    intermediate: &std::path::Path,
    chd_result: Result<chd::ChdConversionResult, OpenDumperError>,
) -> Result<chd::ChdConversionResult, OpenDumperError> {
    match chd_result {
        Ok(mut result) => {
            if let Err(err) = std::fs::remove_dir_all(intermediate) {
                result
                    .limitations
                    .push(format!("intermediate TOC/BIN was not removed: {err}"));
            }
            Ok(result)
        }
        Err(error) => Err(error.with_context(format!(
            "intermediate TOC/BIN preserved for diagnosis: {}",
            intermediate.display()
        ))),
    }
}

fn run_dump(cli: &Cli, args: &DumpArgs) -> Result<i32, OpenDumperError> {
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

    if args.format == ImageFormat::Chd {
        return run_dump_chd(cli, args, &output, &policy);
    }
    if args.format == ImageFormat::Zmd {
        let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
        service.not_implemented(&format!("dump --format {}", format_name(args.format)))?;
        return Ok(0);
    }

    let format = match args.format {
        ImageFormat::BinToc => DumpFormat::BinToc,
        ImageFormat::BinCue => DumpFormat::BinCue,
        ImageFormat::Chd | ImageFormat::Zmd => unreachable!("handled above"),
    };
    let mut dumper = CdrdaoDumper::detect(args.cdrdao.as_deref())?;
    if format == DumpFormat::BinCue {
        let path = detect_toc2cue(args.toc2cue.as_deref())?;
        let executable = ExecutablePolicy::new([path.clone()]).resolve(&path)?;
        dumper = dumper.with_toc2cue(executable);
    }
    let request = DumpRequest::new(&args.drive, output)
        .with_options(dump_options(args))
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

fn print_zmd_probe(probe: &zmd::ZmdProbeResult) {
    println!("format:    {}", probe.format);
    println!("spec:      {}", probe.spec_version);
    println!("platform:  {}", probe.platform);
    println!("title:     {}", probe.title);
    println!("media:     {}", probe.media_count);
    for format in &probe.media_formats {
        println!("media-fmt: {format}");
    }
}

fn run_inspect(cli: &Cli, args: &InspectArgs) -> Result<i32, OpenDumperError> {
    if let Some(input) = &args.input {
        let path = if input.is_dir() {
            let toc = input.join("disc.toc");
            let cue = input.join("disc.cue");
            if toc.exists() {
                toc
            } else if cue.exists() {
                cue
            } else {
                // Fall back: maybe the directory itself is not a dump; try zmd files? no.
                // Keep old behavior (will error on missing toc).
                input.join("disc.toc")
            }
        } else {
            input.clone()
        };

        // ZMD detection by probe (not extension), as required.
        if path.is_file()
            && let Some(probe) = zmd::try_probe_zmd(&path)?
        {
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&probe).map_err(|error| internal(&error))?
                );
            } else {
                print_zmd_probe(&probe);
            }
            return Ok(0);
        }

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

fn print_conversion_result(result: &chd::ChdConversionResult) {
    println!("operation: {}", result.operation);
    println!("source:    {}", result.source.display());
    println!("output:    {}", result.output.display());
    println!("sha256:    {}", result.output_sha256);
    println!("bytes:     {}", result.output_bytes);
    if let Some(track_count) = result.track_count {
        println!("tracks:    {track_count}");
    }
    if let Some(version) = result.chd_version {
        println!("chd:       v{version}");
    }
    for limitation in &result.limitations {
        println!("limitation: {limitation}");
    }
}

fn print_chd_verification_result(result: &chd::ChdVerificationResult) {
    println!("source:       {}", result.source.display());
    println!("file_sha256:  {}", result.file_sha256);
    println!("file_bytes:   {}", result.file_bytes);
    println!("chd_version:  {}", result.chd_version);
    println!("logical:      {}", result.logical_bytes);
    println!("hunk_bytes:   {}", result.hunk_bytes);
    println!("hunk_count:   {}", result.hunk_count);
    if let Some(track_count) = result.track_count {
        println!("tracks:       {track_count}");
    }
    println!("cd:           {}", result.is_cd);
    println!("verification: {}", result.verification);
    for limitation in &result.limitations {
        println!("limitation: {limitation}");
    }
}

fn run_verify(cli: &Cli, image: &std::path::Path) -> Result<i32, OpenDumperError> {
    // ZMD detection by probe, not extension.
    if let Some(_probe) = zmd::try_probe_zmd(image)? {
        let report = zmd::verify_zmd(image, &CancelToken::new())?;
        if !report.ok {
            let error = OpenDumperError::new(ErrorCode::Io, "ZMD verification failed");
            if cli.json {
                println!(
                    "{}",
                    output::error_json_with_data(&error, Some(&report))
                        .map_err(|error| internal(&error))?
                );
                return Ok(exit_code(&error));
            }
            print_zmd_verify_report(&report);
            return Err(error);
        }
        if cli.json {
            println!(
                "{}",
                output::success_json(&report).map_err(|error| internal(&error))?
            );
        } else {
            print_zmd_verify_report(&report);
        }
        return Ok(0);
    }

    let is_chd = image
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("chd"));
    if is_chd {
        let result = chd::verify_chd(image)?;
        if cli.json {
            println!(
                "{}",
                output::success_json(&result).map_err(|error| internal(&error))?
            );
        } else {
            print_chd_verification_result(&result);
        }
        return Ok(0);
    }

    let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
    service.not_implemented("verify")?;
    Ok(0)
}

fn run_convert(cli: &Cli, args: &ConvertArgs) -> Result<i32, OpenDumperError> {
    if args.format == ImageFormat::Zmd {
        return run_convert_zmd(cli, args);
    }

    let output = args.output.clone().ok_or_else(|| {
        OpenDumperError::new(ErrorCode::InvalidArgument, "convert requires --output")
    })?;
    let roots = vec![std::env::current_dir().map_err(OpenDumperError::from)?];
    let policy = OutputPolicy::new(roots);

    let source_kind = chd::detect_source_kind(&args.image)?;
    let result = match args.format {
        ImageFormat::Chd => match source_kind {
            chd::SourceImageKind::Chd => {
                return Err(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    "source is already a CHD; choose --format bin-cue to restore",
                ));
            }
            chd::SourceImageKind::Cue | chd::SourceImageKind::Toc => {
                chd::create_chd_from_image(&args.image, &output, &policy, None)?
            }
        },
        ImageFormat::BinCue => match source_kind {
            chd::SourceImageKind::Chd => chd::extract_chd_to_cuebin(&args.image, &output, &policy)?,
            chd::SourceImageKind::Cue | chd::SourceImageKind::Toc => {
                return Err(OpenDumperError::new(
                    ErrorCode::Unsupported,
                    "conversion between CUE/TOC/BIN formats is not implemented; supported: CUE/TOC/BIN -> CHD and CHD -> BIN/CUE",
                ));
            }
        },
        ImageFormat::BinToc => match source_kind {
            chd::SourceImageKind::Chd => {
                return Err(OpenDumperError::new(
                    ErrorCode::Unsupported,
                    "CHD restore to TOC/BIN is not implemented; use --format bin-cue",
                ));
            }
            chd::SourceImageKind::Cue | chd::SourceImageKind::Toc => {
                return Err(OpenDumperError::new(
                    ErrorCode::Unsupported,
                    "conversion between CUE/TOC/BIN formats is not implemented; supported: CUE/TOC/BIN -> CHD and CHD -> BIN/CUE",
                ));
            }
        },
        ImageFormat::Zmd => unreachable!("handled above"),
    };

    if cli.json {
        println!(
            "{}",
            output::success_json(&result).map_err(|error| internal(&error))?
        );
    } else {
        print_conversion_result(&result);
    }
    Ok(0)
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
        Command::Verify(args) => run_verify(cli, &args.image),
        Command::Compare(_) => service.not_implemented("compare").map(|()| 0),
        Command::Convert(args) => run_convert(cli, args),
        Command::Archive(args) => run_archive(cli, &args.command),
        Command::Report(_) => service.not_implemented("report").map(|()| 0),
        Command::Mcp(_) => service.not_implemented("mcp serve").map(|()| 0),
    }
}

fn default_title_for(path: &std::path::Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty());
    if let Some(stem) = stem {
        // If input is a .cue/.toc inside a dump dir named "disc", prefer parent dir name.
        if stem.eq_ignore_ascii_case("disc")
            && let Some(parent) = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
            && !parent.is_empty()
        {
            return parent.to_string();
        }
        return stem.to_string();
    }
    "Untitled".to_string()
}

fn run_convert_zmd(cli: &Cli, args: &ConvertArgs) -> Result<i32, OpenDumperError> {
    let output = args.output.clone().ok_or_else(|| {
        OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "convert --format zmd requires --output",
        )
    })?;

    let (platform, titles) = if let Some(manifest_path) = &args.manifest {
        let manifest_text = std::fs::read_to_string(manifest_path).map_err(|e| {
            OpenDumperError::new(
                ErrorCode::Io,
                format!("cannot read manifest {}: {e}", manifest_path.display()),
            )
        })?;
        let value: serde_json::Value = serde_json::from_str(&manifest_text).map_err(|e| {
            OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("invalid manifest JSON: {e}"),
            )
        })?;
        let platform = value
            .pointer("/game/platform")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        let mut titles = std::collections::BTreeMap::new();
        if let Some(map) = value.pointer("/game/titles").and_then(|v| v.as_object()) {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    titles.insert(k.clone(), s.to_string());
                }
            }
        }
        if titles.is_empty() {
            titles.insert("en".to_string(), default_title_for(&args.image));
        }
        (platform, titles)
    } else {
        let platform = args
            .platform
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let title = args
            .title
            .clone()
            .unwrap_or_else(|| default_title_for(&args.image));
        let mut titles = std::collections::BTreeMap::new();
        titles.insert("en".to_string(), title);
        (platform, titles)
    };

    let source = zmd::discover_media_source("disc1", &args.image, "optical-disc")?;
    let request = zmd::ZmdPackageRequest::new(output, platform, titles, vec![source]);
    let result = zmd::package_media(&request, &CancelToken::new(), &mut |_| {})?;
    if cli.json {
        println!(
            "{}",
            output::success_json(&result).map_err(|error| internal(&error))?
        );
    } else {
        print_zmd_package_result(&result);
    }
    Ok(0)
}

fn print_zmd_package_result(result: &zmd::ZmdPackageResult) {
    println!("output:    {}", result.output.display());
    println!("manifest:  {}", result.manifest_sha256);
    println!("media:     {}", result.media_count);
    println!("bytes:     {}", result.bytes_written);
    println!("validated: {}", result.validated);
    println!("verified:  {}", result.verified);
    for file in &result.files {
        println!(
            "file:      {} {} {} {}",
            file.role, file.entry_name, file.size, file.sha256
        );
    }
    for limitation in &result.limitations {
        println!("limitation: {limitation}");
    }
}

fn print_zmd_verify_report(report: &zmd::ZmdVerifyReport) {
    println!("archive:   {}", report.path.display());
    println!("ok:        {}", report.ok);
    for entry in &report.entries {
        println!(
            "entry:     {} size={} crc32={:08x} sha256={} ok={}",
            entry.name, entry.size, entry.crc32_actual, entry.sha256, entry.crc_ok
        );
    }
    for failure in &report.failures {
        println!("failure:   {} {}", failure.name, failure.reason);
    }
}

fn run_archive_package(cli: &Cli, args: &ArchivePackageArgs) -> Result<i32, OpenDumperError> {
    let (platform, titles) = if let Some(manifest_path) = &args.manifest {
        let manifest_text = std::fs::read_to_string(manifest_path).map_err(|e| {
            OpenDumperError::new(
                ErrorCode::Io,
                format!("cannot read manifest {}: {e}", manifest_path.display()),
            )
        })?;
        let value: serde_json::Value = serde_json::from_str(&manifest_text).map_err(|e| {
            OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("invalid manifest JSON: {e}"),
            )
        })?;
        let platform = value
            .pointer("/game/platform")
            .and_then(|v| v.as_str())
            .unwrap_or(&args.platform)
            .to_string();
        let mut titles = std::collections::BTreeMap::new();
        if let Some(map) = value.pointer("/game/titles").and_then(|v| v.as_object()) {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    titles.insert(k.clone(), s.to_string());
                }
            }
        }
        if titles.is_empty() {
            let t = args.title.clone().unwrap_or_else(|| "Untitled".to_string());
            titles.insert("en".to_string(), t);
        }
        (platform, titles)
    } else {
        let title = args
            .title
            .clone()
            .or_else(|| args.inputs.first().map(|p| default_title_for(p)))
            .unwrap_or_else(|| "Untitled".to_string());
        let mut titles = std::collections::BTreeMap::new();
        titles.insert("en".to_string(), title);
        (args.platform.clone(), titles)
    };

    let mut media_sources = Vec::new();
    for (i, input) in args.inputs.iter().enumerate() {
        let id = format!("disc{}", i + 1);
        let mut source = zmd::discover_media_source(&id, input, "optical-disc")?;
        source.sequence = Some(u32::try_from(i).unwrap_or(u32::MAX).saturating_add(1));
        media_sources.push(source);
    }

    let request = zmd::ZmdPackageRequest::new(args.output.clone(), platform, titles, media_sources)
        .with_overwrite(args.overwrite);
    let result = zmd::package_media(&request, &CancelToken::new(), &mut |_| {})?;
    if cli.json {
        println!(
            "{}",
            output::success_json(&result).map_err(|error| internal(&error))?
        );
    } else {
        print_zmd_package_result(&result);
    }
    Ok(0)
}

fn run_archive(cli: &Cli, command: &ArchiveCommand) -> Result<i32, OpenDumperError> {
    match command {
        ArchiveCommand::Package(args) => run_archive_package(cli, args),
        ArchiveCommand::Validate(args) => {
            let report = zmd::validate_zmd(&args.archive)?;
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&report).map_err(|error| internal(&error))?
                );
            } else {
                println!("archive:   {}", report.path.display());
                println!("valid:     {}", report.valid);
                println!("entries:   {}", report.entry_count);
                println!("media:     {}", report.media_count);
                for note in &report.notes {
                    println!("note:      {note}");
                }
            }
            Ok(0)
        }
        ArchiveCommand::Verify(args) => {
            let report = zmd::verify_zmd(&args.archive, &CancelToken::new())?;
            if !report.ok {
                let error = OpenDumperError::new(ErrorCode::Io, "ZMD verification failed");
                if cli.json {
                    println!(
                        "{}",
                        output::error_json_with_data(&error, Some(&report))
                            .map_err(|error| internal(&error))?
                    );
                    return Ok(exit_code(&error));
                }
                print_zmd_verify_report(&report);
                return Err(error);
            }
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&report).map_err(|error| internal(&error))?
                );
            } else {
                print_zmd_verify_report(&report);
            }
            Ok(0)
        }
        ArchiveCommand::Extract(args) => {
            let report = zmd::extract_zmd(
                &args.archive,
                &args.output,
                args.overwrite,
                &CancelToken::new(),
            )?;
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&report).map_err(|error| internal(&error))?
                );
            } else {
                println!("archive:   {}", report.archive.display());
                println!("dest:      {}", report.destination.display());
                println!("bytes:     {}", report.bytes);
                for file in &report.files {
                    println!("file:      {} {} {}", file.name, file.size, file.sha256);
                }
            }
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn make_temp_dir(name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "opendumper-cli-test-{}-{name}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        path
    }

    fn sample_chd_result() -> chd::ChdConversionResult {
        chd::ChdConversionResult {
            operation: "create".to_string(),
            source: PathBuf::from("/tmp/src.toc"),
            output: PathBuf::from("/tmp/out.chd"),
            output_sha256: "00".repeat(32),
            output_bytes: 1,
            track_count: Some(1),
            chd_version: Some(5),
            limitations: vec![],
        }
    }

    #[test]
    fn preserves_intermediate_on_chd_failure() {
        let temp = make_temp_dir("preserve-intermediate");
        let intermediate = temp.join("intermediate");
        std::fs::create_dir_all(&intermediate).expect("create intermediate");
        std::fs::write(intermediate.join("disc.toc"), b"dummy").expect("write toc");

        let err = OpenDumperError::new(ErrorCode::Internal, "chd conversion failed");
        let result = preserve_intermediate_on_chd_failure(&intermediate, Err(err));

        let err = result.expect_err("must fail");
        let ctx = err.context().unwrap_or_default();
        assert!(
            ctx.contains("intermediate TOC/BIN preserved for diagnosis:"),
            "context must mention preserved path: {ctx}"
        );
        assert!(
            ctx.contains(&intermediate.display().to_string()),
            "context must include intermediate path: {ctx}"
        );
        assert!(intermediate.exists(), "intermediate dir must be preserved");
        assert!(
            intermediate.join("disc.toc").exists(),
            "intermediate contents must be preserved"
        );

        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn removes_intermediate_on_chd_success() {
        let temp = make_temp_dir("remove-intermediate");
        let intermediate = temp.join("intermediate");
        std::fs::create_dir_all(&intermediate).expect("create intermediate");
        std::fs::write(intermediate.join("disc.toc"), b"dummy").expect("write toc");

        let result = preserve_intermediate_on_chd_failure(&intermediate, Ok(sample_chd_result()))
            .expect("must succeed");
        assert_eq!(result.operation, "create");
        assert!(
            !intermediate.exists(),
            "intermediate dir must be removed on success"
        );

        let _ = std::fs::remove_dir_all(&temp);
    }
}
