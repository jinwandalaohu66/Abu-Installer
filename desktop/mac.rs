use super::{
    command,
    release::{version, Release},
    Result, Workspace, DISK, HEALTH, TRUST,
};
use codex_mac_engine::{self as mac, sys};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub const EXT: &str = "dmg";
pub const SYSTEM: &str = "macOS";
pub const OFFICIAL: &str = "https://chatgpt.com/download/";
pub fn curl() -> PathBuf {
    "/usr/bin/curl".into()
}
pub fn browse(url: &str) {
    let _ = command("/usr/bin/open").arg(url).spawn();
}
pub fn installed() -> Result<Option<String>> {
    match sys::installed_codex_build() {
        Some((name, _)) => sys::read_bundle_short_version(&name)
            .filter(|v| version(v).is_some())
            .map(Some)
            .ok_or(TRUST),
        None => Ok(None),
    }
}
pub fn preflight(r: &Release) -> Result<()> {
    let os = command("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .map_err(|_| HEALTH)?;
    let os = String::from_utf8_lossy(&os.stdout);
    if version(os.trim()) < version(&r.minimum) {
        return Err("系统版本过低，请先更新 macOS 或改用网页。");
    }
    if sys::installed_codex_candidates().len() > 1 {
        return Err("检测到多份桌面应用，请先确认需要保留的版本。");
    }
    if let Some((name, _)) = sys::installed_codex_build() {
        let app = Path::new(&name);
        if mac::swap::codex_running_at(app) {
            return Err("请先保存工作并退出 ChatGPT，再继续更新。");
        }
        use std::os::unix::ffi::OsStrExt;
        let p = std::ffi::CString::new(app.parent().ok_or(DISK)?.as_os_str().as_bytes())
            .map_err(|_| DISK)?;
        if unsafe { libc::access(p.as_ptr(), libc::W_OK) } != 0 {
            return Err("当前账号无法写入应用程序目录，请联系设备管理员。");
        }
    }
    Ok(())
}
pub fn room(dir: &Path, bytes: u64) -> Result<()> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(dir.as_os_str().as_bytes()).map_err(|_| DISK)?;
    let mut stat = MaybeUninit::uninit();
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(DISK);
    }
    let stat = unsafe { stat.assume_init() };
    if stat.f_bavail as u64 * (stat.f_frsize as u64) < bytes * 6 {
        Err(DISK)
    } else {
        Ok(())
    }
}
pub fn open() -> Result<()> {
    let (name, _) = sys::installed_codex_build().ok_or(HEALTH)?;
    mac::gate_reconstructed(Path::new(&name)).map_err(|_| TRUST)?;
    if command("/usr/bin/open")
        .arg(name)
        .status()
        .is_ok_and(|s| s.success())
    {
        Ok(())
    } else {
        Err(HEALTH)
    }
}
struct Mount(PathBuf);
impl Drop for Mount {
    fn drop(&mut self) {
        let _ = command("/usr/bin/hdiutil")
            .arg("detach")
            .arg(&self.0)
            .status();
    }
}
fn verify(p: &Path, r: &Release) -> Result<()> {
    mac::gate_reconstructed(p).map_err(|_| TRUST)?;
    let path = p.to_str().ok_or(TRUST)?;
    let cpu = if r.arch == "x64" { "x86_64" } else { "arm64" };
    if sys::app_arch(path).as_deref() != Some(cpu)
        || sys::read_bundle_short_version(path).as_ref() != Some(&r.version)
        || sys::installed_codex_build_at_path(path)
            .map(|(_, n)| n.to_string())
            .as_ref()
            != Some(&r.build)
    {
        return Err(TRUST);
    }
    Ok(())
}
pub fn install(path: &Path, r: &Release, phase: &dyn Fn(&str)) -> Result<()> {
    // Mount outside any recursively cleaned staging folder. A detach failure
    // must never cause traversal of a mounted volume during cleanup.
    let mount = super::release::cache_dir()?.join(format!("volume-{}", uuid::Uuid::new_v4()));
    if !command("/usr/bin/hdiutil")
        .args([
            "attach",
            "-readonly",
            "-nobrowse",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(&mount)
        .arg(path)
        .status()
        .is_ok_and(|s| s.success())
    {
        return Err(TRUST);
    }
    let volume = Mount(mount);
    let app = ["ChatGPT.app", "Codex.app"]
        .iter()
        .map(|n| volume.0.join(n))
        .find(|p| p.is_dir() && !p.is_symlink())
        .ok_or(TRUST)?;
    verify(&app, r)?;
    preflight(r)?;
    let home = PathBuf::from(std::env::var_os("HOME").ok_or(DISK)?).join("Applications");
    let current = sys::installed_codex_build();
    let dest = if let Some((ref name, n)) = current {
        let p = PathBuf::from(name);
        if p.is_symlink() {
            return Err(TRUST);
        }
        mac::gate_reconstructed(&p).map_err(|_| TRUST)?;
        if n >= r.build.parse::<u64>().map_err(|_| TRUST)? {
            return Err("现有应用已经是此版本或更新，请重新检查。");
        }
        if mac::swap::codex_running_at(&p) {
            return Err("请保存工作并退出 ChatGPT，再重新安装更新。");
        }
        p
    } else {
        fs::create_dir_all(&home).map_err(|_| DISK)?;
        let name = home.join("ChatGPT.app");
        if name.symlink_metadata().is_ok() {
            return Err("应用程序目录已有同名文件，已保留原文件。请改用官方安装。");
        }
        name
    };
    phase("installing");
    let parent = dest.parent().ok_or(DISK)?;
    room(parent, r.size)?;
    let staging = Workspace::new(parent)?;
    let new = staging.0.join("ChatGPT.app");
    if !command("/usr/bin/ditto")
        .arg(&app)
        .arg(&new)
        .status()
        .is_ok_and(|s| s.success())
    {
        return Err(DISK);
    }
    verify(&new, r)?;
    if current != sys::installed_codex_build()
        || dest.is_symlink()
        || current.is_none() && dest.exists()
    {
        return Err(TRUST);
    }
    if current.is_some() && mac::swap::codex_running_at(&dest) {
        return Err("请先退出正在运行的应用。");
    }
    let backup = parent.join(format!(".abu-backup-{}.app", uuid::Uuid::new_v4()));
    mac::swap_in_place(&dest, &new, &backup)
        .map_err(|_| "系统未完成替换，请检查应用程序目录权限。")?;
    phase("health");
    if verify(&dest, r).is_err() {
        if backup.exists() {
            let _ = mac::rollback(&dest, &backup);
        }
        return Err(TRUST);
    }
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(())
}
pub fn gui_error() {
    eprintln!("无法打开助手窗口，请前往 {OFFICIAL}");
}
