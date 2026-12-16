use anyhow::Result;
use std::{fs, process::Command};

#[test]
fn capture_rejects_bad_arguments_before_any_network_call() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("inventory.json");
    fs::write(&path, "{}")?;
    let reject = |args: &[&str]| -> Result<String> {
        let output = Command::new(env!("CARGO_BIN_EXE_spec-mobbin"))
            .args(["capture", "--inventory"])
            .arg(&path)
            .args(args)
            .output()?;
        assert!(!output.status.success());
        Ok(String::from_utf8(output.stderr)?)
    };
    for jobs in ["0", "9"] {
        assert!(reject(&["--jobs", jobs])?.contains("--jobs"));
    }
    assert!(reject(&["--listing", "invalid"])?.contains("--listing"));
    assert!(reject(&["--base-url", "http://127.0.0.1:8000/v1"])?.contains("Release inventory"));
    assert!(reject(&["--base-url", "https://example.com/v1"])?.contains("local endpoint"));
    Ok(())
}
