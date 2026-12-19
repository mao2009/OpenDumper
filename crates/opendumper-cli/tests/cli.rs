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
fn dump_stub_exits_3_and_never_claims_success() {
    let output = run(&["--json", "dump", "--format", "chd"]);
    assert_eq!(output.status.code(), Some(3));
    let document = parse_single_json(&output);
    assert_eq!(document["ok"], false);
    assert_eq!(document["error"]["code"], "NOT_IMPLEMENTED");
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
