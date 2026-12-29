//! Installs LINE from an APK file, or from a bundle of split APKs
//! (.xapk, .apks, .apkm), which `waydroid app install` cannot handle.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::waydroid::{self, Result, Session};

struct Apk {
    path: PathBuf,
    /// ABIs this APK has native code for. Empty means it runs on any.
    abis: BTreeSet<String>,
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>> {
    let file = File::open(path).map_err(|e| format!("เปิดไฟล์ {} ไม่ได้: {e}", path.display()))?;
    zip::ZipArchive::new(file).map_err(|e| format!("{} ไม่ใช่ไฟล์ APK ที่ใช้ได้: {e}", path.display()))
}

fn inspect(path: PathBuf) -> Result<Apk> {
    let zip = open_zip(&path)?;
    let abis = zip
        .file_names()
        .filter_map(|n| Some(n.ok()?.strip_prefix("lib/")?.split_once('/')?.0.to_string()))
        .collect();
    Ok(Apk { path, abis })
}

/// Returns the APKs in `path`: the file itself, or the splits of a bundle
/// unpacked into `dir`.
fn load(path: &Path, dir: &Path) -> Result<Vec<Apk>> {
    let mut zip = open_zip(path)?;
    if zip
        .file_names()
        .any(|n| n.is_ok_and(|n| n == "AndroidManifest.xml"))
    {
        return Ok(vec![inspect(path.to_path_buf())?]);
    }
    let mut apks = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("อ่านไฟล์ใน {} ไม่ได้: {e}", path.display()))?;
        if !entry.name().is_ok_and(|n| n.ends_with(".apk")) {
            continue;
        }
        // Numbered names, so a path inside the bundle cannot escape `dir`.
        let target = dir.join(format!("{i}.apk"));
        File::create(&target)
            .and_then(|mut f| std::io::copy(&mut entry, &mut f))
            .map_err(|e| format!("แตกไฟล์ {} ไม่ได้: {e}", path.display()))?;
        apks.push(inspect(target)?);
    }
    if apks.is_empty() {
        return Err(format!("ไม่พบไฟล์ APK ใน {}", path.display()));
    }
    Ok(apks)
}

/// Drops the splits built for other processors.
fn select(apks: Vec<Apk>, supported: &[String]) -> Result<Vec<PathBuf>> {
    let offered: BTreeSet<&String> = apks.iter().flat_map(|a| &a.abis).collect();
    let chosen = supported.iter().find(|abi| offered.contains(abi)).cloned();
    if chosen.is_none() && !offered.is_empty() {
        let list = |v: Vec<&str>| v.join(", ");
        return Err(format!(
            "ไฟล์นี้เป็นรุ่นสำหรับ {} แต่ Waydroid เครื่องนี้รองรับ {}\n\
             ถ้าเป็นไฟล์ ARM บนเครื่อง PC ให้ติดตั้งตัวแปลง ARM (libndk หรือ libhoudini) ก่อน ดูวิธีใน README",
            list(offered.iter().map(|s| s.as_str()).collect()),
            list(supported.iter().map(|s| s.as_str()).collect()),
        ));
    }
    Ok(apks
        .into_iter()
        .filter(|a| a.abis.is_empty() || chosen.as_ref().is_some_and(|c| a.abis.contains(c)))
        .map(|a| a.path)
        .collect())
}

pub fn install(path: &Path) -> Result<()> {
    let dir = tempfile::tempdir().map_err(|e| format!("สร้างโฟลเดอร์ชั่วคราวไม่ได้: {e}"))?;
    let apks = load(path, dir.path())?;
    waydroid::ensure_ready()?;
    let selected = select(apks, &waydroid::abis()?)?;

    println!("กำลังติดตั้ง ...");
    let log = match selected.as_slice() {
        [single] => waydroid::install_apk(&utf8(single)?)?.all(),
        many => install_splits(many)?,
    };

    // The install command reports success even when Android refuses the file.
    let deadline = Instant::now() + Duration::from_secs(30);
    while !waydroid::line_installed()? {
        if Instant::now() >= deadline {
            return Err(format!("ติดตั้งแล้วแต่ไม่พบ LINE ใน Waydroid\n{log}"));
        }
        sleep(Duration::from_secs(1));
    }
    Ok(())
}

fn utf8(path: &Path) -> Result<String> {
    // Waydroid resolves the path itself, so it must not depend on our cwd.
    std::path::absolute(path)
        .ok()
        .and_then(|p| p.to_str().map(String::from))
        .ok_or_else(|| format!("ใช้ชื่อไฟล์ {} ไม่ได้", path.display()))
}

fn install_splits(paths: &[PathBuf]) -> Result<String> {
    let Session::Running { ip: Some(ip) } = waydroid::status()? else {
        return Err("Waydroid ยังไม่มี IP ตรวจเครือข่ายของ Waydroid แล้วลองใหม่".into());
    };
    let device = format!("{ip}:5555");
    waydroid::run("adb", &["connect", &device], Duration::from_secs(30))
        .map_err(|e| format!("ไฟล์แบบหลายส่วนต้องใช้ adb ติดตั้งด้วย `sudo apt install adb`\n{e}"))?;

    let paths = paths.iter().map(|p| utf8(p)).collect::<Result<Vec<_>>>()?;
    let mut args = vec!["-s", &device, "install-multiple", "-r"];
    args.extend(paths.iter().map(String::as_str));
    let out = waydroid::run("adb", &args, Duration::from_secs(300))?;
    let log = out.all();
    if log.contains("unauthorized") {
        // The prompt is only visible while the Android window is open.
        return Err(
            "Android ยังไม่อนุญาต adb ให้รัน `waydroid show-full-ui` กดอนุญาต แล้วรันคำสั่งนี้อีกครั้ง".into(),
        );
    }
    if out.ok {
        Ok(log)
    } else {
        Err(format!("ติดตั้งไม่สำเร็จ\n{log}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn apk(names: &[&str]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn bundle(dir: &Path) -> PathBuf {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in [
            ("manifest.json", b"{}".to_vec()),
            ("../base.apk", apk(&["AndroidManifest.xml"])),
            ("config.arm64_v8a.apk", apk(&["lib/arm64-v8a/a.so"])),
            ("config.x86_64.apk", apk(&["lib/x86_64/a.so"])),
            ("config.mdpi.apk", apk(&["res/a.png"])),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&data).unwrap();
        }
        let path = dir.join("line.xapk");
        std::fs::write(&path, zip.finish().unwrap().into_inner()).unwrap();
        path
    }

    fn names(paths: Vec<PathBuf>) -> Vec<String> {
        paths
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn abis(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn picks_the_best_abi_and_keeps_shared_splits() {
        let (src, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let path = bundle(src.path());
        let pick =
            |list: &[&str]| names(select(load(&path, out.path()).unwrap(), &abis(list)).unwrap());
        assert_eq!(pick(&["x86_64", "arm64-v8a"]), ["1.apk", "3.apk", "4.apk"]);
        assert_eq!(pick(&["arm64-v8a"]), ["1.apk", "2.apk", "4.apk"]);
    }

    #[test]
    fn rejects_an_apk_for_another_processor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("line.apk");
        std::fs::write(&path, apk(&["AndroidManifest.xml", "lib/arm64-v8a/a.so"])).unwrap();
        let apks = load(&path, dir.path()).unwrap();
        let err = select(apks, &abis(&["x86_64", "x86"])).unwrap_err();
        assert!(err.contains("arm64-v8a"), "{err}");
    }

    #[test]
    fn rejects_a_file_that_is_not_an_apk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("line.apk");
        std::fs::write(&path, "nope").unwrap();
        assert!(load(&path, dir.path()).is_err());
    }
}
