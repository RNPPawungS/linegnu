mod doctor;
mod install;
mod setup;
mod waydroid;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use waydroid::{LINE_PACKAGE, Result};

/// ใช้ LINE ตัวจริงบน Linux ผ่าน Waydroid
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// เปิด LINE (ค่าเริ่มต้นเมื่อไม่ระบุคำสั่ง)
    Open,
    /// ตรวจว่าเครื่องพร้อมใช้หรือไม่ พร้อมวิธีแก้
    Doctor,
    /// ติดตั้ง LINE จากไฟล์ .apk, .xapk, .apks หรือ .apkm
    Install { file: PathBuf },
    /// เพิ่ม LINE ในเมนู และให้ทำงานเบื้องหลังเพื่อรับแจ้งเตือน
    Setup,
    /// ยกเลิกสิ่งที่ setup ทำไว้ โดยไม่ลบ LINE หรือข้อมูลแชต
    Unsetup,
    /// ปิดแล้วเปิด LINE ใหม่เมื่อค้าง
    Restart,
    /// หยุด LINE และ Waydroid
    Stop,
}

fn open() -> Result<()> {
    waydroid::ensure_ready()?;
    if !waydroid::line_installed()? {
        return Err(
            "ยังไม่ได้ติดตั้ง LINE: ติดตั้งจาก Play Store ใน Waydroid หรือรัน `linegnu install ไฟล์`".into(),
        );
    }
    waydroid::launch(LINE_PACKAGE)
}

fn run(command: Cmd) -> Result<ExitCode> {
    match command {
        Cmd::Open => open()?,
        Cmd::Doctor => {
            return Ok(if doctor::doctor() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        Cmd::Install { file } => {
            install::install(&file)?;
            println!("ติดตั้ง LINE แล้ว เปิดด้วย `linegnu`");
        }
        Cmd::Setup => {
            setup::setup()?;
            println!("เพิ่ม LINE ในเมนูแล้ว และจะทำงานเบื้องหลังทุกครั้งที่เข้าสู่ระบบ");
        }
        Cmd::Unsetup => setup::unsetup()?,
        Cmd::Restart => {
            waydroid::stop()?;
            open()?;
        }
        Cmd::Stop => waydroid::stop()?,
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let command = Cli::parse().command.unwrap_or(Cmd::Open);
    run(command).unwrap_or_else(|error| {
        eprintln!("ผิดพลาด: {error}");
        // Started from the menu there is no terminal to show the error in.
        if !std::io::stderr().is_terminal() {
            let args = ["--app-name=linegnu", "เปิด LINE ไม่สำเร็จ", &error];
            let _ = waydroid::run("notify-send", &args, std::time::Duration::from_secs(5));
        }
        ExitCode::FAILURE
    })
}
