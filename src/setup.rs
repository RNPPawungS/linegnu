//! Desktop integration: a menu entry, and a systemd user service that keeps
//! LINE running so notifications arrive without an open window.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::waydroid::{self, LINE_PACKAGE, Result, UNIT};

fn base_dir(var: &str, fallback: &str) -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(var).filter(|d| Path::new(d).is_absolute()) {
        return Ok(dir.into());
    }
    let home = std::env::var_os("HOME").ok_or("ไม่พบตัวแปร HOME")?;
    Ok(Path::new(&home).join(fallback))
}

fn data_dir() -> Result<PathBuf> {
    base_dir("XDG_DATA_HOME", ".local/share")
}

fn unit_path() -> Result<PathBuf> {
    Ok(base_dir("XDG_CONFIG_HOME", ".config")?
        .join("systemd/user")
        .join(UNIT))
}

fn desktop_path() -> Result<PathBuf> {
    Ok(data_dir()?.join("applications/linegnu.desktop"))
}

fn write(path: &Path, text: &str) -> Result<()> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, text))
        .map_err(|e| format!("เขียนไฟล์ {} ไม่ได้: {e}", path.display()))
}

/// Quotes a program path for the Exec key of a desktop entry.
fn quote_exec(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            // Escaped once for the quoting rule and once for the string value.
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

fn desktop_entry(exe: &str, icon: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=LINE (linegnu)\n\
         Comment=LINE for Android in Waydroid\n\
         Exec={} open\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Network;InstantMessaging;\n\
         StartupWMClass=waydroid.{LINE_PACKAGE}\n",
        quote_exec(exe)
    )
}

const SERVICE: &str = "[Unit]\n\
    Description=Waydroid session for LINE (linegnu)\n\
    PartOf=graphical-session.target\n\
    After=graphical-session.target\n\
    \n\
    [Service]\n\
    ExecStart=/usr/bin/env waydroid session start\n\
    Restart=on-failure\n\
    RestartSec=5\n\
    \n\
    [Install]\n\
    WantedBy=graphical-session.target\n";

fn systemctl(args: &[&str]) -> Result<()> {
    let args = [&["--user"], args].concat();
    let out = waydroid::run("systemctl", &args, Duration::from_secs(60))?;
    if out.ok {
        Ok(())
    } else {
        Err(format!(
            "systemctl {} ไม่สำเร็จ\n{}",
            args.join(" "),
            out.all()
        ))
    }
}

pub fn setup() -> Result<()> {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(String::from))
        .ok_or("หาตำแหน่งของโปรแกรม linegnu ไม่ได้")?;

    waydroid::ensure_ready()?;
    // Show LINE as its own window instead of a full Android screen.
    waydroid::set_prop("persist.waydroid.multi_windows", "true")?;
    // By default Waydroid sleeps once no app window is open, so no message
    // would arrive until the next launch.
    waydroid::set_prop("persist.waydroid.suspend", "false")?;
    // The properties take effect in the next session, which the service starts.
    waydroid::stop()?;

    let icon = data_dir()?.join(format!("waydroid/data/icons/{LINE_PACKAGE}.png"));
    write(
        &desktop_path()?,
        &desktop_entry(&exe, &icon.to_string_lossy()),
    )?;
    write(&unit_path()?, SERVICE)?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", UNIT])?;
    waydroid::ensure_ready()
}

/// Undoes `setup`. LINE, its data and Waydroid itself stay.
pub fn unsetup() -> Result<()> {
    let unit = unit_path()?;
    if unit.exists() {
        systemctl(&["disable", "--now", UNIT])?;
    }
    for path in [unit, desktop_path()?] {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("ลบไฟล์ {} ไม่ได้: {e}", path.display()));
            }
            _ => {}
        }
    }
    systemctl(&["daemon-reload"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_special_characters() {
        assert_eq!(quote_exec("/opt/my app/x"), "\"/opt/my app/x\"");
        assert_eq!(quote_exec("/a$b%c"), r#""/a\\$b%%c""#);
    }
}
