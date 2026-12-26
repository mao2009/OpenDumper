//! CLI tests for ZMD archive integration.

use std::fs;
use std::path::PathBuf;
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

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "opendumper-zmd-cli-{name}-{}-{}",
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

fn make_synthetic_cue_bin(dir: &std::path::Path) {
    let mut bin = Vec::new();
    for i in 0..2048u32 {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    fs::write(dir.join("disc.bin"), &bin).expect("bin");
    fs::write(
        dir.join("disc.cue"),
        "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
    )
    .expect("cue");
}

#[test]
fn convert_to_zmd_and_inspect_by_probe() {
    let dir = temp_dir("convert-inspect");
    make_synthetic_cue_bin(&dir);
    let out = dir.join("game.zmd");

    let convert = run(&[
        "--json",
        "convert",
        dir.join("disc.cue").to_str().unwrap(),
        "--format",
        "zmd",
        "--output",
        out.to_str().unwrap(),
        "--title",
        "Synthetic Disc",
        "--platform",
        "ps1",
    ]);
    assert_eq!(
        convert.status.code(),
        Some(0),
        "convert failed: {}",
        String::from_utf8_lossy(&convert.stderr)
    );
    let doc = parse_single_json(&convert);
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["data"]["validated"], true);
    assert_eq!(doc["data"]["verified"], true);
    assert_eq!(doc["data"]["media_count"], 1);

    // inspect --input game.zmd must identify via ZmdArchive::probe, not extension.
    let inspect = run(&["--json", "inspect", "--input", out.to_str().unwrap()]);
    assert_eq!(
        inspect.status.code(),
        Some(0),
        "inspect failed: {}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let doc = parse_single_json(&inspect);
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["data"]["format"], "ZMD");
    assert_eq!(doc["data"]["spec_version"], "0.1.0-draft");
    assert_eq!(doc["data"]["platform"], "ps1");
    assert_eq!(doc["data"]["title"], "Synthetic Disc");
    assert_eq!(doc["data"]["media_count"], 1);

    // verify command should also detect ZMD by probe.
    let verify = run(&["--json", "verify", out.to_str().unwrap()]);
    assert_eq!(
        verify.status.code(),
        Some(0),
        "verify failed: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let doc = parse_single_json(&verify);
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["data"]["ok"], true);

    let _ = fs::remove_dir_all(dir);
}
