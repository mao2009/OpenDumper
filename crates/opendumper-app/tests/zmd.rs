//! Integration tests for ZMD packaging/validation/extraction.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use opendumper_app::process::CancelToken;
use opendumper_app::zmd::{self, ZmdPackageRequest, ZmdProgress};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "opendumper-zmd-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn titles(en: &str) -> BTreeMap<String, String> {
    let mut t = BTreeMap::new();
    t.insert("en".to_string(), en.to_string());
    t
}

fn write_file(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn make_synthetic_cue_bin(dir: &Path, stem: &str) -> (PathBuf, PathBuf) {
    let cue = dir.join(format!("{stem}.cue"));
    let bin = dir.join(format!("{stem}.bin"));
    let mut bin_data = Vec::new();
    for i in 0..4096u32 {
        bin_data.extend_from_slice(&i.to_le_bytes());
    }
    write_file(&bin, &bin_data);
    let cue_text =
        format!("FILE \"{stem}.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n");
    write_file(&cue, cue_text.as_bytes());
    (cue, bin)
}

fn make_synthetic_iso(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let mut data = vec![0u8; 2048 * 32];
    for (i, b) in data.iter_mut().enumerate() {
        *b = u8::try_from(i % 251).unwrap_or(0);
    }
    let pvd = 16 * 2048;
    data[pvd] = 0x01;
    data[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
    write_file(&path, &data);
    path
}

fn make_synthetic_chd(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let mut data = b"MComprHD synthetic test payload\n".to_vec();
    for i in 0..1024u32 {
        data.extend_from_slice(&i.to_be_bytes());
    }
    write_file(&path, &data);
    path
}

#[test]
fn package_cue_bin_round_trip_and_sha_match() {
    let dir = temp_dir("cue-bin");
    let src = dir.join("src");
    let (cue, bin) = make_synthetic_cue_bin(&src, "disc");

    let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
    let out = dir.join("out/game.zmd");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Synthetic Game"), vec![source]);
    let mut events = Vec::new();
    let result =
        zmd::package_media(&request, &CancelToken::new(), &mut |e| events.push(e)).unwrap();

    assert!(out.exists());
    assert!(result.validated);
    assert!(result.verified);
    assert_eq!(result.media_count, 1);
    assert_eq!(result.files.len(), 2);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, ZmdProgress::Started { .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, ZmdProgress::Completed { .. }))
    );

    let probe = zmd::probe_zmd(&out).unwrap();
    assert_eq!(probe.format, "ZMD");
    assert_eq!(probe.spec_version, "0.1.0-draft");
    assert_eq!(probe.platform, "ps1");
    assert_eq!(probe.title, "Synthetic Game");
    assert_eq!(probe.media_count, 1);

    let validation = zmd::validate_zmd(&out).unwrap();
    assert!(validation.valid);

    let verify = zmd::verify_zmd(&out, &CancelToken::new()).unwrap();
    assert!(verify.ok);
    assert!(
        verify.failures.is_empty(),
        "failures: {:?}",
        verify.failures
    );

    let extract_dir = dir.join("extract");
    let extracted = zmd::extract_zmd(&out, &extract_dir, false, &CancelToken::new()).unwrap();
    let cue_hash = zmd_core::verify::sha256_file(&cue).unwrap();
    let bin_hash = zmd_core::verify::sha256_file(&bin).unwrap();

    let extracted_cue = extracted
        .files
        .iter()
        .find(|f| f.name.ends_with("disc.cue"))
        .unwrap();
    let extracted_bin = extracted
        .files
        .iter()
        .find(|f| f.name.ends_with("disc.bin"))
        .unwrap();
    assert_eq!(extracted_cue.sha256, cue_hash);
    assert_eq!(extracted_bin.sha256, bin_hash);
    assert_eq!(
        fs::read(&cue).unwrap(),
        fs::read(&extracted_cue.path).unwrap()
    );
    assert_eq!(
        fs::read(&bin).unwrap(),
        fs::read(&extracted_bin.path).unwrap()
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn package_multi_disc_mixed_media() {
    let dir = temp_dir("mixed");
    let src = dir.join("src");
    let (cue, bin) = make_synthetic_cue_bin(&src, "disc1");
    let iso = make_synthetic_iso(&src, "disc2.iso");
    let chd = make_synthetic_chd(&src, "disc3.chd");

    let src1 = zmd::discover_media_source("disc1", &cue, "optical-disc")
        .unwrap()
        .with_sequence(1)
        .with_label("Disc 1");
    let src2 = zmd::discover_media_source("disc2", &iso, "optical-disc")
        .unwrap()
        .with_sequence(2)
        .with_label("Disc 2");
    let src3 = zmd::discover_media_source("disc3", &chd, "optical-disc")
        .unwrap()
        .with_sequence(3)
        .with_label("Disc 3");

    let out = dir.join("mixed.zmd");
    let mut t = titles("Multi Disc Synthetic");
    t.insert("ja".to_string(), "合成テスト".to_string());
    let request = ZmdPackageRequest::new(&out, "ps1", t, vec![src1, src2, src3]);
    let result = zmd::package_media(&request, &CancelToken::new(), &mut |_| {}).unwrap();

    assert_eq!(result.media_count, 3);
    assert!(result.verified);

    let probe = zmd::probe_zmd(&out).unwrap();
    assert_eq!(probe.media_count, 3);
    assert_eq!(
        probe.titles.get("ja").map(String::as_str),
        Some("合成テスト")
    );
    assert_eq!(
        probe.media_formats,
        vec!["bin-cue".to_string(), "iso".to_string(), "chd".to_string()]
    );

    let validation = zmd::validate_zmd(&out).unwrap();
    assert!(validation.valid);
    assert_eq!(validation.media_count, 3);

    let extract_dir = dir.join("extract");
    let extracted = zmd::extract_zmd(&out, &extract_dir, false, &CancelToken::new()).unwrap();

    let cue_hash = zmd_core::verify::sha256_file(&cue).unwrap();
    let bin_hash = zmd_core::verify::sha256_file(&bin).unwrap();
    let iso_hash = zmd_core::verify::sha256_file(&iso).unwrap();
    let chd_hash = zmd_core::verify::sha256_file(&chd).unwrap();

    let find = |suffix: &str| {
        extracted
            .files
            .iter()
            .find(|f| f.name.ends_with(suffix))
            .unwrap()
            .sha256
            .clone()
    };
    assert_eq!(find("disc1.cue"), cue_hash);
    assert_eq!(find("disc1.bin"), bin_hash);
    assert_eq!(find("disc2.iso"), iso_hash);
    assert_eq!(find("disc3.chd"), chd_hash);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn malformed_and_path_traversal_are_rejected() {
    let dir = temp_dir("malformed");
    let out = dir.join("bad.zmd");
    fs::write(&out, b"this is not a zip").unwrap();

    let probe = zmd::try_probe_zmd(&out).unwrap();
    assert!(probe.is_none(), "non-zip should not be identified as ZMD");

    let err = zmd::validate_zmd(&out).unwrap_err();
    let msg = format!("{err}");
    assert!(
        msg.contains("ZMD")
            || msg.contains("ZIP")
            || msg.contains("zip")
            || msg.contains("NotZmd")
            || msg.contains("not a ZMD")
            || msg.contains("Invalid")
            || msg.contains("invalid")
    );

    // Path traversal archive created with python zipfile.
    let traversal = dir.join("traversal.zmd");
    let status = std::process::Command::new("python3")
        .args([
            "-c",
            r#"
import zipfile, json, sys
p = sys.argv[1]
m = {
  "format":"ZMD","version":"0.1.0-draft",
  "game":{"platform":"ps1","titles":{"en":"Evil"}},
  "media":[{"id":"disc1","type":"optical-disc","format":"bin","entry":"../evil.bin","files":["../evil.bin"]}]
}
with zipfile.ZipFile(p, 'w') as z:
    z.writestr('manifest.json', json.dumps(m))
    z.writestr('../evil.bin', b'evil')
"#,
            traversal.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let err = zmd::probe_zmd(&traversal).unwrap_err();
    let msg = err.to_string().to_lowercase();
    assert!(
        msg.contains("unsafe")
            || msg.contains("path")
            || msg.contains("traversal")
            || msg.contains("invalid"),
        "unexpected: {msg}"
    );

    let err = zmd::validate_zmd(&traversal).unwrap_err();
    let msg = err.to_string().to_lowercase();
    assert!(
        msg.contains("unsafe")
            || msg.contains("path")
            || msg.contains("traversal")
            || msg.contains("invalid"),
        "unexpected: {msg}"
    );

    let extract_dir = dir.join("extract");
    let err = zmd::extract_zmd(&traversal, &extract_dir, false, &CancelToken::new()).unwrap_err();
    let msg = err.to_string().to_lowercase();
    assert!(
        msg.contains("unsafe")
            || msg.contains("path")
            || msg.contains("traversal")
            || msg.contains("invalid")
            || msg.contains("not a zmd"),
        "unexpected: {msg}"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cancellation_is_reported() {
    let dir = temp_dir("cancel");
    let src = dir.join("src");
    let (cue, _bin) = make_synthetic_cue_bin(&src, "disc");
    let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
    let out = dir.join("out.zmd");
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Cancel"), vec![source]);

    let cancel = CancelToken::new();
    cancel.cancel();
    let err = zmd::package_media(&request, &cancel, &mut |_| {}).unwrap_err();
    let msg = err.to_string().to_lowercase();
    assert!(msg.contains("cancel"), "unexpected: {msg}");
    assert!(
        !out.exists(),
        "cancelled packaging must not leave final output"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn large_file_streams_and_round_trips() {
    let dir = temp_dir("large");
    let src = dir.join("src");
    fs::create_dir_all(&src).unwrap();
    // 8 MiB synthetic payload, written in chunks (no huge in-memory literal).
    let bin_path = src.join("disc.bin");
    let mut f = fs::File::create(&bin_path).unwrap();
    {
        use std::io::Write;
        let chunk = vec![0xA5u8; 1024 * 1024];
        for _ in 0..8 {
            f.write_all(&chunk).unwrap();
        }
    }
    drop(f);
    let cue_path = src.join("disc.cue");
    fs::write(
        &cue_path,
        b"FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
    )
    .unwrap();

    let source = zmd::discover_media_source("disc1", &cue_path, "optical-disc").unwrap();
    let out = dir.join("large.zmd");
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Large Synthetic"), vec![source]);
    let result = zmd::package_media(&request, &CancelToken::new(), &mut |_| {}).unwrap();
    assert!(result.verified);
    assert_eq!(
        result.bytes_written,
        8 * 1024 * 1024
            + b"FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n".len()
                as u64
    );

    let extract_dir = dir.join("extract");
    let extracted = zmd::extract_zmd(&out, &extract_dir, false, &CancelToken::new()).unwrap();
    let src_hash = zmd_core::verify::sha256_file(&bin_path).unwrap();
    let got = extracted
        .files
        .iter()
        .find(|f| f.name.ends_with("disc.bin"))
        .unwrap();
    assert_eq!(got.sha256, src_hash);
    assert_eq!(got.size, 8 * 1024 * 1024);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn python_zipfile_can_extract_packaged_bytes() {
    let dir = temp_dir("pyzip");
    let src = dir.join("src");
    let (cue, bin) = make_synthetic_cue_bin(&src, "disc");
    let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
    let out = dir.join("game.zmd");
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Zip Compat"), vec![source]);
    zmd::package_media(&request, &CancelToken::new(), &mut |_| {}).unwrap();

    let extract_dir = dir.join("pyextract");
    fs::create_dir_all(&extract_dir).unwrap();
    let status = std::process::Command::new("python3")
        .args([
            "-c",
            "import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])",
            out.to_str().unwrap(),
            extract_dir.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success(), "python zipfile extraction failed");

    let extracted_bin = extract_dir.join("media/disc1/disc.bin");
    let extracted_cue = extract_dir.join("media/disc1/disc.cue");
    assert_eq!(fs::read(&bin).unwrap(), fs::read(&extracted_bin).unwrap());
    assert_eq!(fs::read(&cue).unwrap(), fs::read(&extracted_cue).unwrap());

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn backward_compat_with_prior_zmd_tooling_layout() {
    // Simulate an archive produced by prior ZMD tooling/layout (v0.1.0-draft
    // manifest shape, standard ZIP, STORE media). We build it with Python's
    // zipfile to represent an external/prior producer.
    let dir = temp_dir("compat");
    let archive = dir.join("compat.zmd");
    let bin_bytes: Vec<u8> = (0u32..2048).flat_map(u32::to_le_bytes).collect();
    let cue_bytes =
        b"FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n".to_vec();
    let manifest = serde_json::json!({
        "format": "ZMD",
        "version": "0.1.0-draft",
        "game": {"platform": "ps1", "titles": {"en": "Compat Game"}},
        "media": [{
            "id": "disc1",
            "type": "optical-disc",
            "format": "bin-cue",
            "entry": "media/disc1/disc.cue",
            "files": ["media/disc1/disc.cue", "media/disc1/disc.bin"]
        }]
    });

    let status = std::process::Command::new("python3")
        .args([
            "-c",
            r"
import zipfile, json, sys, base64
p, manifest, cue, bin_data = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
m = json.loads(manifest)
cue_b = base64.b64decode(cue.encode())
bin_b = base64.b64decode(bin_data.encode())
with zipfile.ZipFile(p, 'w') as z:
    z.writestr('manifest.json', json.dumps(m, indent=2) + '\n')
    z.writestr(zipfile.ZipInfo('media/disc1/disc.cue'), cue_b, compress_type=zipfile.ZIP_STORED)
    z.writestr(zipfile.ZipInfo('media/disc1/disc.bin'), bin_b, compress_type=zipfile.ZIP_STORED)
",
            archive.to_str().unwrap(),
            &manifest.to_string(),
            &base64_encode(&cue_bytes),
            &base64_encode(&bin_bytes),
        ])
        .status()
        .unwrap();
    assert!(status.success(), "python zipfile creation failed");

    // Our code must probe/validate/verify/extract it.
    let probe = zmd::probe_zmd(&archive).unwrap();
    assert_eq!(probe.spec_version, "0.1.0-draft");
    assert_eq!(probe.title, "Compat Game");

    let validation = zmd::validate_zmd(&archive).unwrap();
    assert!(validation.valid);

    let verify = zmd::verify_zmd(&archive, &CancelToken::new()).unwrap();
    assert!(verify.ok);

    let extract_dir = dir.join("extract");
    let extracted = zmd::extract_zmd(&archive, &extract_dir, false, &CancelToken::new()).unwrap();
    let got_cue = fs::read(
        extracted
            .files
            .iter()
            .find(|f| {
                std::path::Path::new(&f.name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cue"))
            })
            .unwrap()
            .path
            .clone(),
    )
    .unwrap();
    let got_bin = fs::read(
        extracted
            .files
            .iter()
            .find(|f| {
                std::path::Path::new(&f.name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
            })
            .unwrap()
            .path
            .clone(),
    )
    .unwrap();
    assert_eq!(got_cue, cue_bytes);
    assert_eq!(got_bin, bin_bytes);

    let _ = fs::remove_dir_all(dir);
}

fn base64_encode(bytes: &[u8]) -> String {
    // minimal standard base64 encoder to avoid adding a dep; used only in tests.
    const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = u32::from(bytes[i]);
        let b1 = if i + 1 < bytes.len() {
            u32::from(bytes[i + 1])
        } else {
            0
        };
        let b2 = if i + 2 < bytes.len() {
            u32::from(bytes[i + 2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(STD[((triple >> 18) & 63) as usize] as char);
        out.push(STD[((triple >> 12) & 63) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(STD[((triple >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < bytes.len() {
            out.push(STD[(triple & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

#[test]
fn overwrite_false_refuses_and_keeps_existing_output() {
    let dir = temp_dir("overwrite-no");
    let src = dir.join("src");
    let (cue, _bin) = make_synthetic_cue_bin(&src, "disc");
    let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
    let out = dir.join("game.zmd");
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Original"), vec![source.clone()]);
    zmd::package_media(&request, &CancelToken::new(), &mut |_| {}).unwrap();
    let original = fs::read(&out).unwrap();

    let request2 = ZmdPackageRequest::new(&out, "ps1", titles("Replacement"), vec![source]);
    let err = zmd::package_media(&request2, &CancelToken::new(), &mut |_| {}).unwrap_err();
    let msg = err.to_string().to_lowercase();
    assert!(
        msg.contains("overwrite") || msg.contains("exists"),
        "unexpected: {msg}"
    );
    assert_eq!(
        fs::read(&out).unwrap(),
        original,
        "existing output must not be changed"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn overwrite_true_replaces_output_atomically() {
    let dir = temp_dir("overwrite-yes");
    let src = dir.join("src");
    let (cue, _bin) = make_synthetic_cue_bin(&src, "disc");
    let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
    let out = dir.join("game.zmd");
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Original"), vec![source.clone()]);
    zmd::package_media(&request, &CancelToken::new(), &mut |_| {}).unwrap();

    let request2 = ZmdPackageRequest::new(&out, "ps1", titles("Replacement"), vec![source])
        .with_overwrite(true);
    let result = zmd::package_media(&request2, &CancelToken::new(), &mut |_| {}).unwrap();
    assert!(result.verified);
    let probe = zmd::probe_zmd(&out).unwrap();
    assert_eq!(probe.title, "Replacement");

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn failed_package_leaves_no_staging_or_output() {
    let dir = temp_dir("cleanup");
    let src = dir.join("src");
    let (cue, bin) = make_synthetic_cue_bin(&src, "disc");
    let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
    let out = dir.join("out/game.zmd");
    fs::create_dir_all(out.parent().unwrap()).unwrap();

    // Force failure during add: remove companion so add_file fails.
    fs::remove_file(&bin).unwrap();
    let request = ZmdPackageRequest::new(&out, "ps1", titles("Broken"), vec![source]);
    let err = zmd::package_media(&request, &CancelToken::new(), &mut |_| {}).unwrap_err();
    let _ = err;

    assert!(!out.exists(), "final output must not exist on failure");
    let leftovers: Vec<_> = fs::read_dir(out.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.contains("opendumper-zmd-staging"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "staging files left behind: {leftovers:?}"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn post_finish_validation_failure_removes_staging_and_keeps_output_absent() {
    // Force a post-finish SHA mismatch: hash pass sees content A, add_file reads content B.
    // We keep size and mtime identical so ArchiveWriter's own change detection does not fire.
    let mut saw_post_finish_failure = false;
    for attempt in 0..40 {
        let dir = temp_dir(&format!("post-finish-{attempt}"));
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        let bin = src.join("disc.bin");
        let cue = src.join("disc.cue");
        let content_a = vec![0x41u8; 256 * 1024];
        let content_b = vec![0x42u8; 256 * 1024];
        fs::write(&bin, &content_a).unwrap();
        fs::write(
            &cue,
            b"FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();
        // Reference file preserves the original mtime.
        let mref = src.join("mtime-ref");
        fs::copy(&bin, &mref).unwrap();

        let source = zmd::discover_media_source("disc1", &cue, "optical-disc").unwrap();
        let out = dir.join("game.zmd");
        let request = ZmdPackageRequest::new(&out, "ps1", titles("Race"), vec![source]);

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop2 = stop.clone();
        let bin2 = bin.clone();
        let mref2 = mref.clone();
        let flip_a = content_a.clone();
        let flip_b = content_b.clone();
        let flipper = std::thread::spawn(move || {
            while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = fs::write(&bin2, &flip_b);
                let _ = std::process::Command::new("touch")
                    .args(["-r", mref2.to_str().unwrap(), bin2.to_str().unwrap()])
                    .status();
                let _ = fs::write(&bin2, &flip_a);
                let _ = std::process::Command::new("touch")
                    .args(["-r", mref2.to_str().unwrap(), bin2.to_str().unwrap()])
                    .status();
            }
        });

        let result = zmd::package_media(&request, &CancelToken::new(), &mut |_| {});
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = flipper.join();

        match result {
            Ok(_) => {
                // Race not hit; archive is valid. No staging/output issue to assert except no staging.
                let leftovers: Vec<_> = fs::read_dir(&dir)
                    .unwrap()
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.contains("opendumper-zmd-staging"))
                    .collect();
                assert!(
                    leftovers.is_empty(),
                    "staging left behind on success: {leftovers:?}"
                );
            }
            Err(err) => {
                let msg = err.to_string();
                // We only count the post-finish SHA mismatch case.
                if msg.contains("SHA-256 mismatch") {
                    saw_post_finish_failure = true;
                    assert!(
                        !out.exists(),
                        "final output must not exist after post-finish failure: {msg}"
                    );
                    let leftovers: Vec<_> = fs::read_dir(&dir)
                        .unwrap()
                        .filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .filter(|n| n.contains("opendumper-zmd-staging"))
                        .collect();
                    assert!(
                        leftovers.is_empty(),
                        "staging left behind after post-finish failure: {leftovers:?}"
                    );
                    let _ = fs::remove_dir_all(&dir);
                    break;
                }
                // Other failures (e.g. ArchiveWriter detected change) are acceptable but not the target case.
                assert!(
                    !out.exists(),
                    "final output must not exist on failure: {msg}"
                );
                let leftovers: Vec<_> = fs::read_dir(&dir)
                    .unwrap()
                    .filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| n.contains("opendumper-zmd-staging"))
                    .collect();
                assert!(
                    leftovers.is_empty(),
                    "staging left behind on failure: {leftovers:?}"
                );
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }
    assert!(
        saw_post_finish_failure,
        "did not observe post-finish SHA mismatch; race test was inconclusive"
    );
}
