//! Checks the things that most often stop LINE from working in Waydroid.

use std::path::Path;
use std::time::Duration;

use crate::waydroid::{self, Session};

enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Default)]
struct Report {
    failed: bool,
}

impl Report {
    fn add(&mut self, level: Level, text: &str) {
        let mark = match level {
            Level::Ok => "✓",
            Level::Warn => "!",
            Level::Fail => {
                self.failed = true;
                "✗"
            }
        };
        println!("{mark} {text}");
    }

    fn check(&mut self, ok: bool, good: &str, otherwise: Level, bad: &str) {
        if ok {
            self.add(Level::Ok, good);
        } else {
            self.add(otherwise, bad);
        }
    }
}

/// Waydroid forwards Android notifications to the desktop from 1.6.0.
fn forwards_notifications(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (1, 6)
}

/// Prints the report and returns whether LINE should be able to run.
pub fn doctor() -> bool {
    let mut r = Report::default();

    r.check(
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
        "หน้าจอเป็นแบบ Wayland",
        Level::Fail,
        "หน้าจอไม่ใช่ Wayland: ออกจากระบบ แล้วเลือกเซสชันที่ไม่ใช่ Xorg ในหน้าล็อกอิน",
    );

    let filesystems = std::fs::read_to_string("/proc/filesystems").unwrap_or_default();
    r.check(
        filesystems
            .lines()
            .any(|l| l.trim_end().ends_with("binder"))
            || Path::new("/dev/binder").exists(),
        "kernel รองรับ binder",
        Level::Fail,
        "kernel ไม่รองรับ binder ซึ่ง Waydroid ต้องใช้: ใช้ kernel ที่เปิด ANDROID_BINDER",
    );

    if Path::new("/proc/driver/nvidia/version").exists() {
        r.add(
            Level::Warn,
            "ใช้ไดรเวอร์ NVIDIA: Waydroid อาจแสดงจอดำ ให้ใช้การ์ดจอในตัว CPU หรือวาดภาพด้วยซอฟต์แวร์",
        );
    }

    let version = match waydroid::version() {
        Ok(v) => v,
        Err(_) => {
            r.add(Level::Fail, "ยังไม่ได้ติดตั้ง Waydroid: ดูวิธีติดตั้งใน README");
            return false;
        }
    };
    r.check(
        forwards_notifications(&version),
        &format!("Waydroid {version} ส่งแจ้งเตือนมาที่เดสก์ท็อปได้"),
        Level::Warn,
        &format!("Waydroid {version} ยังส่งแจ้งเตือนมาที่เดสก์ท็อปไม่ได้: อัปเดตเป็น 1.6.0 ขึ้นไป"),
    );

    let container = ["is-active", "waydroid-container"];
    r.check(
        waydroid::run("systemctl", &container, Duration::from_secs(10)).is_ok_and(|o| o.ok),
        "บริการ waydroid-container ทำงานอยู่",
        Level::Fail,
        "บริการ waydroid-container ไม่ทำงาน: รัน `sudo systemctl enable --now waydroid-container`",
    );

    match waydroid::status() {
        Ok(Session::Running { ip }) => {
            r.check(
                ip.is_some(),
                "Waydroid ได้ IP แล้ว",
                Level::Warn,
                "Waydroid ยังไม่มี IP: ถ้าเปิดไฟร์วอลล์ไว้ ให้อนุญาต waydroid0 (ดู README)",
            );
            running_checks(&mut r);
        }
        Ok(Session::Stopped) => r.add(
            Level::Warn,
            "Waydroid ยังไม่เริ่ม จึงยังตรวจ LINE ไม่ได้: รัน `linegnu open` แล้วตรวจอีกครั้ง",
        ),
        Ok(Session::NotInitialized) => r.add(
            Level::Fail,
            "Waydroid ยังไม่มีระบบ Android: รัน `sudo waydroid init -s GAPPS`",
        ),
        Err(e) => r.add(Level::Fail, &e),
    }
    !r.failed
}

fn running_checks(r: &mut Report) {
    match waydroid::line_installed() {
        Ok(true) => r.add(Level::Ok, "ติดตั้ง LINE แล้ว"),
        Ok(false) => r.add(
            Level::Fail,
            "ยังไม่ได้ติดตั้ง LINE: ติดตั้งจาก Play Store ใน Waydroid หรือรัน `linegnu install ไฟล์`",
        ),
        Err(e) => r.add(Level::Fail, &e),
    }
    match waydroid::get_prop("persist.waydroid.suspend") {
        Ok(v) => r.check(
            v == "false",
            "Waydroid ไม่หลับเมื่อปิดหน้าต่าง",
            Level::Warn,
            "Waydroid จะหลับเมื่อปิดหน้าต่าง ทำให้ไม่ได้รับแจ้งเตือน: รัน `linegnu setup`",
        ),
        Err(e) => r.add(Level::Warn, &e),
    }
    if let Ok(abis) = waydroid::abis() {
        let arm = abis.iter().any(|a| a.starts_with("arm"));
        r.check(
            arm,
            "รันแอปรุ่น ARM ได้",
            Level::Warn,
            "รันแอปรุ่น ARM ไม่ได้: ถ้า LINE ติดตั้งไม่ได้หรือปิดตัวเอง ให้ติดตั้งตัวแปลง ARM (ดู README)",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        for (version, expected) in [
            ("1.5.4", false),
            ("1.6.0", true),
            ("1.10.0", true),
            ("2.0", true),
        ] {
            assert_eq!(forwards_notifications(version), expected, "{version}");
        }
    }
}
