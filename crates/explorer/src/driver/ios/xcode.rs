//! Build the UI test bundle once, then run one XCTest per exploration.
use super::Device;
use crate::model::digest;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use spec::Fields;
use std::{
    env, fs,
    net::{Ipv6Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const NATIVE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/native");

fn info(device: &Device, item: &str, options: &[&str]) -> Result<Value> {
    let output = Command::new("xcrun")
        .args([
            "devicectl",
            "device",
            "info",
            item,
            "--device",
            &device.udid,
        ])
        .args(options)
        .args(["--quiet", "--timeout", "20", "--json-output", "-"])
        .output()
        .context("Explorer needs Xcode with devicectl on macOS")?;
    ensure!(
        output.status.success(),
        "Cannot read {item} from the paired iOS device"
    );
    let mut json: Value = serde_json::from_slice(&output.stdout)?;
    Ok(json["result"].take())
}

fn tunnel(details: &Value) -> Result<Ipv6Addr> {
    let connection = &details["properties"]["connection"];
    ensure!(
        connection["state"] == "connected" && connection["pairingState"] == "paired",
        "Connect and pair the selected device in Xcode"
    );
    let ip: Ipv6Addr = connection["tunnelIPAddressString"]
        .text()
        .parse()
        .context("Missing CoreDevice tunnel. Check Developer Mode and the selected Xcode")?;
    ensure!(
        ip.is_unique_local(),
        "Expected a private CoreDevice IPv6 tunnel"
    );
    Ok(ip)
}

fn build(device: &Device) -> Result<PathBuf> {
    let native = Path::new(NATIVE);
    let version = Command::new("xcodebuild").arg("-version").output()?;
    ensure!(
        version.status.success(),
        "Select a working Xcode installation"
    );
    let mut inputs = version.stdout;
    inputs.extend_from_slice(device.team.as_bytes());
    inputs.extend_from_slice(device.udid.as_bytes());
    for source in [
        "Explorer.xcodeproj/project.xcproj",
        "Explorer.xcodeproj/xcshareddata/xcschemes/Explorer.xcscheme",
        "ExplorerUITests.swift",
        "Channel.swift",
    ] {
        inputs.extend(fs::read(native.join(source))?);
    }
    let cache = native.join("../../../target/spec-explorer/ios");
    let products = cache.join(digest(&inputs));
    if !products.is_dir() {
        eprintln!("Building and signing Explorer with Xcode…");
        fs::create_dir_all(&cache)?;
        let derived = tempfile::tempdir_in(&cache)?;
        let result = Command::new("xcodebuild")
            .args(["build-for-testing", "-quiet", "-project"])
            .arg(native.join("Explorer.xcodeproj"))
            .args([
                "-scheme",
                "Explorer",
                "-destination",
                &device.destination(),
                "-derivedDataPath",
            ])
            .arg(derived.path())
            .arg(format!("DEVELOPMENT_TEAM={}", device.team))
            .status()?;
        ensure!(
            result.success(),
            "Could not sign Explorer. Check your Xcode development team and profile"
        );
        fs::rename(derived.path().join("Build/Products"), &products)?;
    }
    fs::read_dir(&products)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|p| p.extension().is_some_and(|e| e == "xctestrun"))
        .context("Explorer build is incomplete. Clear target/spec-explorer/ios and rebuild")
}

pub(super) struct Runner {
    child: Child,
    // Xcode logs and results are local to this invocation.
    _scratch: TempDir,
}

impl Runner {
    pub(super) fn launch(
        device: &Device,
        phone: &str,
        host: &str,
        port: u16,
    ) -> Result<(Self, TcpStream)> {
        device.check()?;
        let installed = info(
            device,
            "apps",
            &["--include-default-apps", "--bundle-id", &device.bundle_id],
        )?;
        ensure!(
            installed["apps"]
                .items()
                .iter()
                .any(|app| app["bundleIdentifier"] == device.bundle_id),
            "The requested app is not installed on this device"
        );
        let plan = build(device)?;
        let details = info(device, "details", &[])?;
        ensure!(
            details["properties"]["hardware"]["udid"]
                .text()
                .eq_ignore_ascii_case(&device.udid),
            "Use the hardware UDID of the selected device"
        );
        let ip = tunnel(&details)?;
        ensure!(
            info(device, "lockState", &[])?["passcodeRequired"] == false,
            "Unlock the paired device before starting Explorer"
        );
        let scratch = tempfile::tempdir()?;
        eprintln!("Starting Explorer on the paired device…");
        let child = Command::new("xcodebuild")
            .args(["test-without-building", "-xctestrun"])
            .arg(plan)
            .args([
                "-destination",
                &device.destination(),
                "-parallel-testing-enabled",
                "NO",
                "-collect-test-diagnostics",
                "never",
                "-resultBundlePath",
            ])
            .arg(scratch.path().join("Run.xcresult"))
            // This bundle is already signed. Avoid re-indexing the user's
            // provisioning profiles for every test-without-building session.
            .env("CFFIXED_USER_HOME", scratch.path())
            .env("TEST_RUNNER_EXPLORER_ADDRESS", ip.to_string())
            .env("TEST_RUNNER_EXPLORER_PORT", port.to_string())
            .env("TEST_RUNNER_EXPLORER_BUNDLE", &device.bundle_id)
            .env("TEST_RUNNER_EXPLORER_PHONE", phone)
            .env("TEST_RUNNER_EXPLORER_HOST", host)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut runner = Self {
            child,
            _scratch: scratch,
        };
        let addr = SocketAddr::new(ip.into(), port);
        let start = Instant::now();
        loop {
            if let Some(exit) = runner.child.try_wait()? {
                bail!(
                    "Explorer exited before connecting ({exit}). Check device trust, signing and lock state"
                );
            }
            if let Ok(socket) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
                return Ok((runner, socket));
            }
            ensure!(
                start.elapsed() < Duration::from_secs(240),
                "Explorer startup timed out"
            );
            thread::sleep(Duration::from_millis(200));
        }
    }

    pub(super) fn finish(&mut self) -> Result<()> {
        crate::driver::wait_for_exit(&mut self.child, "Explorer UI test")
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        crate::driver::reap(&mut self.child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_connected_paired_coredevice_tunnels() {
        let mut details = json!({"properties":{"connection":{
            "state":"connected","pairingState":"paired","tunnelIPAddressString":"fd12:1234::1"
        }}});
        assert!(tunnel(&details).is_ok());
        for bad in ["::", "::1", "192.168.1.11", "2606:1234::1", ""] {
            details["properties"]["connection"]["tunnelIPAddressString"] = json!(bad);
            assert!(tunnel(&details).is_err());
        }
        details["properties"]["connection"]["tunnelIPAddressString"] = json!("fd12:1234::1");
        details["properties"]["connection"]["pairingState"] = json!("unpaired");
        assert!(tunnel(&details).is_err());
    }
}
