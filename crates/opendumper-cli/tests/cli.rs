//! CLI contract tests: one JSON document, stable exit codes, no fake success.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_opendumper"))
        .args(args)
        .output()
        .expect("the opendumper binary must run")
}

fn parse_single_json(output: &Output) -> serde_json::Value {
    let stdout = String::from_utf8(output.stdout.clone()).expect("stdout must be UTF-8");
    serde_json::from_str(&stdout).expect("stdout must contain exactly one JSON document")
}

#[test]
fn doctor_json_is_one_document() {
    let output = run(&["--json", "doctor"]);
    let document = parse_single_json(&output);
    assert_eq!(document["schema_version"], 1);
    assert!(document["ok"].is_boolean());
    // An unhealthy environment is allowed to exit 4, but it must still be one
    // document and must not claim success.
    if output.status.code() == Some(0) {
        assert_eq!(document["ok"], true);
    } else {
        assert_eq!(document["ok"], false);
        assert!(document["error"]["code"].is_string());
    }
}

#[test]
fn drives_json_is_one_document() {
    let output = run(&["--json", "drives"]);
    assert_eq!(output.status.code(), Some(0));
    let document = parse_single_json(&output);
    assert_eq!(document["schema_version"], 1);
    assert_eq!(document["ok"], true);
    assert!(document["data"].is_array());
}

#[test]
fn dump_chd_requires_output() {
    let output = run(&["--json", "dump", "--format", "chd"]);
    assert_eq!(output.status.code(), Some(2));
    let document = parse_single_json(&output);
    assert_eq!(document["ok"], false);
    assert_eq!(document["error"]["code"], "INVALID_ARGUMENT");
}

#[test]
fn human_stub_reports_the_unsupported_code() {
    let output = run(&["verify", "game.cue"]);
    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("NOT_IMPLEMENTED"), "stderr: {stderr}");
}

#[test]
fn json_usage_error_is_one_document() {
    let output = run(&["--json", "dump", "--format", "bogus"]);
    assert_eq!(output.status.code(), Some(2));
    let document = parse_single_json(&output);
    assert_eq!(document["ok"], false);
    assert_eq!(document["error"]["code"], "INVALID_ARGUMENT");
}

#[test]
fn absurd_timeout_is_a_structured_usage_error() {
    let output = run(&[
        "--json",
        "dump",
        "--format",
        "bin-toc",
        "--output",
        "/tmp/opendumper-never-created",
        "--timeout-seconds",
        "0",
    ]);
    assert_eq!(output.status.code(), Some(2));
    let document = parse_single_json(&output);
    assert_eq!(document["error"]["code"], "INVALID_ARGUMENT");
}

#[test]
fn inspect_identifies_a_synthetic_pc_engine_image() {
    let dir = std::env::temp_dir().join(format!("opd-cli-inspect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut bin = vec![0_u8; 4 * 2352];
    let offset = 2352 + 16 + 0x20;
    bin[offset..offset + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
    std::fs::write(dir.join("disc.bin"), &bin).expect("bin");
    std::fs::write(
        dir.join("disc.toc"),
        "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 0\n",
    )
    .expect("toc");

    let output = run(&[
        "--json",
        "inspect",
        "--input",
        dir.join("disc.toc").to_str().expect("utf-8 path"),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let document = parse_single_json(&output);
    assert_eq!(document["data"]["platform"], "pc_engine_cd_rom2");
    assert_eq!(document["data"]["status"], "identified");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verify_non_chd_still_not_implemented() {
    let output = run(&["--json", "verify", "game.cue"]);
    assert_eq!(output.status.code(), Some(3));
    let document = parse_single_json(&output);
    assert_eq!(document["ok"], false);
    assert_eq!(document["error"]["code"], "NOT_IMPLEMENTED");
}

#[test]
fn verify_chd_missing_file_is_structured_error() {
    let output = run(&["--json", "verify", "/tmp/does-not-exist-opendumper.chd"]);
    assert_ne!(output.status.code(), Some(0));
    let document = parse_single_json(&output);
    assert_eq!(document["ok"], false);
    assert!(document["error"]["code"].is_string());
}
