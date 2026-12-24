use super::{command, release::Release, Result, DISK, HEALTH, TRUST};
use codex_win_engine as win;
use std::path::{Path, PathBuf};
pub const EXT: &str = "msix";
pub const SYSTEM: &str = "Windows";
pub const OFFICIAL: &str = "https://apps.microsoft.com/detail/9PLM9XGG6VKS";
fn system() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32")
}
pub fn curl() -> PathBuf {
    system().join("curl.exe")
}
pub fn browse(url: &str) {
    // The caller supplies fixed https destinations or the support mailto address.
    let _ = command(system().join("rundll32.exe"))
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
}
pub fn installed() -> Result<Option<String>> {
    let value = win::registered_msix_package_full_name()
        .map_err(|_| "无法读取已安装的应用，请检查 Windows 应用安装组件。")?;
    match value {
        Some(id) if id.starts_with("OpenAI.Codex_") && id.ends_with("__2p2nqsd0c76g0") => id
            .split('_')
            .nth(1)
            .filter(|v| super::release::version(v).is_some())
            .map(|v| Some(v.to_string()))
            .ok_or(TRUST),
        Some(_) => Err(TRUST),
        None => Ok(None),
    }
}
pub fn preflight(_: &Release) -> Result<()> {
    use windows_sys::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};
    let mut os = OSVERSIONINFOW::default();
    os.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    if unsafe { GetVersionExW(&mut os) } == 0 || os.dwBuildNumber < 17763 {
        return Err("请使用 64 位 Windows 10（17763 或更高版本）或 Windows 11。");
    }
    if !curl().is_file() {
        return Err("系统下载组件不可用，请改用微软商店。");
    }
    ensure_not_running()?;
    if matches!(
        win::probe_capabilities().recommendation,
        win::SideloadRecommendation::PortableFallback
    ) {
        return Err("这台电脑缺少安装组件或受到策略限制。请用微软商店安装，或联系设备管理员。");
    }
    Ok(())
}
fn ensure_not_running() -> Result<()> {
    let script = r#"$ErrorActionPreference='Stop'
$p = Get-AppxPackage -Name 'OpenAI.Codex' | Select-Object -First 1
if ($null -ne $p -and $p.InstallLocation) {
  $prefix = $p.InstallLocation.TrimEnd('\') + '\'
  $busy = Get-Process -Name 'ChatGPT','Codex' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($prefix,[System.StringComparison]::OrdinalIgnoreCase) }
  if($busy) { exit 2 }
}
exit 0"#;
    let result = command(system().join("WindowsPowerShell/v1.0/powershell.exe"))
        .args([
            "-NoLogo",
            "-NonInteractive",
            "-NoProfile",
            "-Command",
            script,
        ])
        .output();
    match result.ok().and_then(|v| v.status.code()) {
        Some(0) => Ok(()),
        Some(2) => Err("应用正在运行。请保存工作并退出 ChatGPT，再重试。"),
        _ => Err("无法确认应用状态，请检查系统安装组件或使用微软商店。"),
    }
}
pub fn room(dir: &Path, bytes: u64) -> Result<()> {
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    let mut free = 0u64;
    let p = dir.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            p.as_ptr(),
            &mut free,
            null_mut(),
            null_mut(),
        )
    };
    if ok == 0 || free < bytes * 4 {
        Err(DISK)
    } else {
        Ok(())
    }
}
pub fn open() -> Result<()> {
    if installed()?.is_none() {
        return Err(HEALTH);
    }
    let report = win::verify_msix_health_with_options(true);
    if report.verified && report.healthy {
        Ok(())
    } else {
        Err(HEALTH)
    }
}
pub fn install(path: &Path, r: &Release, phase: &dyn Fn(&str)) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    // Keep the verified file immutable until the system deployment call returns.
    let _guard = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
        .map_err(|_| TRUST)?;
    if win::sha256_file(path).map_err(|_| TRUST)? != r.digest {
        return Err(TRUST);
    }
    let signature = win::verify_openai_authenticode(path).map_err(|_| TRUST)?;
    if !signature.is_valid_openai() {
        return Err(TRUST);
    }
    let id = win::read_msix_identity(path).map_err(|_| TRUST)?;
    win::validate_codex_identity(&id, &r.version, Some(&r.arch)).map_err(|_| TRUST)?;
    if win::canonical_codex_package_moniker(&id).map_err(|_| TRUST)?
        != format!("OpenAI.Codex_{}_{}__2p2nqsd0c76g0", r.version, r.arch)
    {
        return Err(TRUST);
    }
    if win::precheck_msix_dependencies(path).should_route_portable() {
        return Err("电脑缺少所需框架，建议通过微软商店补齐依赖后安装。");
    }
    if installed()?.is_some_and(|v| win::compare_versions(&v, &r.version).is_ge()) {
        return Err("电脑已安装相同或更高版本，请重新检查。");
    }
    ensure_not_running()?;
    phase("installing");
    // Limit the operation to the user-confirmed, verified MSIX. No service stops,
    // policy changes, forced app termination or automatic portable conversion.
    let ps = system().join("WindowsPowerShell/v1.0/powershell.exe");
    let result=command(ps).env("ABU_VERIFIED_MSIX",path).args(["-NoLogo","-NonInteractive","-NoProfile","-Command",
        "try { Add-AppxPackage -Path $env:ABU_VERIFIED_MSIX -ErrorAction Stop } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }"]).output().map_err(|_|HEALTH)?;
    if !result.status.success() {
        let detail = String::from_utf8_lossy(&result.stderr).to_ascii_lowercase();
        return Err(if detail.contains("80073d02") {
            "0x80073D02 · 应用正被占用。请保存工作，关闭 ChatGPT 后再试。"
        } else if detail.contains("80073cf3") {
            "0x80073CF3 · 系统依赖组件缺失，请通过微软商店安装。"
        } else if detail.contains("80070005") || detail.contains("800702e4") {
            "系统需要管理员批准，请从下方微软官方渠道完成确认。"
        } else {
            "系统未完成安装。请改用微软官方入口，按系统提示确认权限。"
        });
    }
    phase("health");
    if installed()?.as_deref() != Some(&r.version) {
        return Err(HEALTH);
    }
    Ok(())
}
pub fn gui_error() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    let s = "无法打开阿布助手。请从微软商店安装 ChatGPT。\0"
        .encode_utf16()
        .collect::<Vec<_>>();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            s.as_ptr(),
            std::ptr::null(),
            MB_ICONERROR,
        );
    }
}
