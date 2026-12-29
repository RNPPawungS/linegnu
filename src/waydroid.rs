//! Thin wrapper around the `waydroid` command line tool.

use std::io::{Read, Seek};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const LINE_PACKAGE: &str = "jp.naver.line.android";
pub const UNIT: &str = "linegnu.service";

const QUICK: Duration = Duration::from_secs(20);

pub type Result<T> = std::result::Result<T, String>;

pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn all(&self) -> String {
        format!("{}\n{}", self.stdout.trim(), self.stderr.trim())
            .trim()
            .to_string()
    }
}

/// Runs a command, killing it if it outlives `timeout`. Waydroid can wait many
/// minutes for an Android service that never appears.
///
/// Output goes to files rather than pipes, so a daemon the command leaves
/// behind (such as the adb server) cannot keep us waiting on an open pipe.
pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<Output> {
    let temp = || tempfile::tempfile().map_err(|e| format!("สร้างไฟล์ชั่วคราวไม่ได้: {e}"));
    let (mut out, mut err) = (temp()?, temp()?);
    let stdio = |f: &std::fs::File| {
        f.try_clone()
            .map(Stdio::from)
            .map_err(|e| format!("เตรียมรันคำสั่งไม่ได้: {e}"))
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdio(&out)?)
        .stderr(stdio(&err)?)
        .spawn()
        .map_err(|e| format!("รันคำสั่ง {program} ไม่ได้: {e}"))?;

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "`{program} {}` ไม่ตอบภายใน {} วินาที",
                    args.join(" "),
                    timeout.as_secs()
                ));
            }
            Err(e) => return Err(format!("รอคำสั่ง {program} ไม่ได้: {e}")),
        }
    };

    let read = |f: &mut std::fs::File| {
        let mut bytes = Vec::new();
        let _ = f.rewind();
        let _ = f.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Ok(Output {
        ok: status.success(),
        stdout: read(&mut out),
        stderr: read(&mut err),
    })
}

fn waydroid(args: &[&str], timeout: Duration) -> Result<Output> {
    run("waydroid", args, timeout)
}

#[derive(Debug, PartialEq)]
pub enum Session {
    NotInitialized,
    Stopped,
    Running { ip: Option<String> },
}

pub fn parse_status(text: &str) -> Session {
    if text.contains("not initialized") {
        return Session::NotInitialized;
    }
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
            .map(str::trim)
    };
    if field("Session") != Some("RUNNING") {
        return Session::Stopped;
    }
    let ip = field("IP address")
        .filter(|ip| *ip != "UNKNOWN")
        .map(String::from);
    Session::Running { ip }
}

pub fn status() -> Result<Session> {
    Ok(parse_status(&waydroid(&["status"], QUICK)?.stdout))
}

pub fn version() -> Result<String> {
    Ok(waydroid(&["--version"], QUICK)?.stdout.trim().to_string())
}

pub fn get_prop(key: &str) -> Result<String> {
    let out = waydroid(&["prop", "get", key], QUICK)?;
    Ok(out.stdout.trim().to_string())
}

/// Sets a property and reads it back, because `waydroid prop set` exits with 0
/// even when it fails.
pub fn set_prop(key: &str, value: &str) -> Result<()> {
    let out = waydroid(&["prop", "set", key, value], QUICK)?;
    if get_prop(key)? == value {
        Ok(())
    } else {
        Err(format!("ตั้งค่า {key} ไม่สำเร็จ\n{}", out.all()))
    }
}

/// The Android ABIs this Waydroid can run, best first. ARM entries appear on a
/// PC only when an ARM translator is installed.
pub fn abis() -> Result<Vec<String>> {
    let list = get_prop("ro.product.cpu.abilist")?;
    Ok(list
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

pub fn line_installed() -> Result<bool> {
    let out = waydroid(&["app", "list"], QUICK)?;
    Ok(out
        .stdout
        .lines()
        .any(|l| l.strip_prefix("packageName:").map(str::trim) == Some(LINE_PACKAGE)))
}

pub fn install_apk(path: &str) -> Result<Output> {
    waydroid(&["app", "install", path], Duration::from_secs(300))
}

pub fn launch(package: &str) -> Result<()> {
    let out = waydroid(&["app", "launch", package], Duration::from_secs(60))?;
    if out.ok {
        Ok(())
    } else {
        Err(format!("เปิดแอปไม่สำเร็จ\n{}", out.all()))
    }
}

fn unit_installed() -> bool {
    run("systemctl", &["--user", "cat", UNIT], QUICK).is_ok_and(|o| o.ok)
}

/// Makes sure the session runs and Android has finished booting.
pub fn ensure_ready() -> Result<()> {
    match status()? {
        Session::NotInitialized => {
            return Err(
                "Waydroid ยังไม่ได้ติดตั้งระบบ Android ให้รัน `sudo waydroid init -s GAPPS` ก่อน".into(),
            );
        }
        Session::Running { .. } => {}
        Session::Stopped => start_session()?,
    }

    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        // Asking for a property blocks until Android answers, so only ask once
        // the session is up.
        if matches!(status()?, Session::Running { .. })
            && get_prop("sys.boot_completed").is_ok_and(|v| v == "1")
        {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(
                "Android เริ่มทำงานไม่เสร็จภายใน 2 นาที ลองรัน `linegnu doctor` เพื่อหาสาเหตุ".into(),
            );
        }
        sleep(Duration::from_millis(500));
    }
}

fn start_session() -> Result<()> {
    eprintln!("กำลังเริ่ม Waydroid ...");
    if unit_installed() {
        let out = run("systemctl", &["--user", "start", UNIT], QUICK)?;
        return if out.ok {
            Ok(())
        } else {
            Err(format!("เริ่ม {UNIT} ไม่สำเร็จ\n{}", out.all()))
        };
    }
    // `waydroid session start` stays in the foreground for the whole session.
    // Its own process group keeps Ctrl+C in this terminal from ending it.
    Command::new("waydroid")
        .args(["session", "start"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
        .map_err(|e| format!("เริ่ม Waydroid ไม่ได้: {e}"))
}

pub fn stop() -> Result<()> {
    if unit_installed() {
        run(
            "systemctl",
            &["--user", "stop", UNIT],
            Duration::from_secs(120),
        )?;
    }
    if matches!(status()?, Session::Running { .. }) {
        waydroid(&["session", "stop"], Duration::from_secs(60))?;
    }
    match status()? {
        Session::Running { .. } => Err("Waydroid ยังไม่หยุดทำงาน".into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_running_status() {
        let text = "Session:\tRUNNING\nContainer:\tFROZEN\nVendor type:\tMAINLINE\n\
                    IP address:\t192.168.240.112\nSession user:\tpean(1000)\n";
        let ip = Some("192.168.240.112".to_string());
        assert_eq!(parse_status(text), Session::Running { ip });
    }

    #[test]
    fn unknown_ip_is_none() {
        let text = "Session:\tRUNNING\nIP address:\tUNKNOWN\n";
        assert_eq!(parse_status(text), Session::Running { ip: None });
    }

    #[test]
    fn reads_stopped_and_uninitialized() {
        assert_eq!(
            parse_status("Session:\tSTOPPED\nVendor type:\tMAINLINE\n"),
            Session::Stopped
        );
        assert_eq!(
            parse_status("Waydroid is not initialized, run \"waydroid init\"\n"),
            Session::NotInitialized
        );
    }

    #[test]
    fn run_times_out() {
        let start = Instant::now();
        assert!(run("sleep", &["10"], Duration::from_millis(200)).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
