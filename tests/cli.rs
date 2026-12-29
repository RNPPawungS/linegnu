//! Runs the real binary against stand-ins for waydroid, systemctl and adb.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Fake(tempfile::TempDir);

impl Fake {
    fn new(flags: &[&str]) -> Self {
        let fake = Fake(tempfile::tempdir().unwrap());
        for flag in flags {
            std::fs::write(fake.path(flag), "").unwrap();
        }
        fake
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn run(&self, args: &[&str]) -> Output {
        let bin = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bin");
        Command::new(env!("CARGO_BIN_EXE_linegnu"))
            .args(args)
            .env("PATH", format!("{bin}:{}", std::env::var("PATH").unwrap()))
            .env("FAKE", self.0.path())
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_DATA_HOME", self.path("data"))
            .output()
            .unwrap()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.path("calls")).unwrap_or_default()
    }
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&[&out.stdout[..], &out.stderr[..]].concat()).into_owned()
}

fn zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn open_starts_the_session_then_launches_line() {
    let fake = Fake::new(&["line"]);
    let out = fake.run(&[]);
    assert!(out.status.success(), "{}", text(&out));
    let calls = fake.calls();
    let start = calls.find("waydroid session start").unwrap();
    let launch = calls
        .find("waydroid app launch jp.naver.line.android")
        .unwrap();
    assert!(start < launch, "{calls}");
}

#[test]
fn open_without_line_fails_and_notifies() {
    let fake = Fake::new(&["running"]);
    let out = fake.run(&["open"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("ยังไม่ได้ติดตั้ง LINE"));
    assert!(!fake.calls().contains("app launch"));
    assert!(fake.calls().contains("notify-send"));
}

#[test]
fn open_reports_missing_android_image() {
    let out = Fake::new(&["uninitialized"]).run(&["open"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("waydroid init"));
}

#[test]
fn installs_a_single_apk() {
    let fake = Fake::new(&["running"]);
    std::fs::write(
        fake.path("line.apk"),
        zip(&[("AndroidManifest.xml", vec![])]),
    )
    .unwrap();
    let out = fake.run(&["install", fake.path("line.apk").to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(fake.calls().contains("waydroid app install /"));
}

fn write_bundle(fake: &Fake) -> String {
    let base = zip(&[("AndroidManifest.xml", vec![])]);
    let arm = zip(&[("lib/arm64-v8a/a.so", vec![])]);
    let path = fake.path("line.xapk");
    std::fs::write(
        &path,
        zip(&[("base.apk", base), ("config.arm64_v8a.apk", arm)]),
    )
    .unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn installs_a_split_bundle_with_adb() {
    let fake = Fake::new(&["running"]);
    let out = fake.run(&["install", &write_bundle(&fake)]);
    assert!(out.status.success(), "{}", text(&out));
    let calls = fake.calls();
    assert!(
        calls.contains("adb -s 192.168.240.112:5555 install-multiple -r"),
        "{calls}"
    );
}

#[test]
fn explains_an_unauthorized_adb() {
    let fake = Fake::new(&["running", "unauthorized"]);
    let out = fake.run(&["install", &write_bundle(&fake)]);
    assert!(!out.status.success());
    assert!(text(&out).contains("show-full-ui"));
}

#[test]
fn setup_then_unsetup() {
    let fake = Fake::new(&["line"]);
    let out = fake.run(&["setup"]);
    assert!(out.status.success(), "{}", text(&out));
    let suspend = std::fs::read_to_string(fake.path("prop.persist.waydroid.suspend")).unwrap();
    assert_eq!(suspend.trim(), "false");
    let unit = fake.path("config/systemd/user/linegnu.service");
    let desktop = fake.path("data/applications/linegnu.desktop");
    assert!(unit.exists() && desktop.exists());
    assert!(fake.path("running").exists());
    assert!(
        fake.calls()
            .contains("systemctl --user start linegnu.service")
    );

    let out = fake.run(&["unsetup"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(!unit.exists() && !desktop.exists());
}

#[test]
fn stop_ends_the_session() {
    let fake = Fake::new(&["running"]);
    assert!(fake.run(&["stop"]).status.success());
    assert!(!fake.path("running").exists());
}
