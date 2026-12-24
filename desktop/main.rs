#![cfg_attr(windows, windows_subsystem = "windows")]
mod assistant;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "mac.rs")]
mod platform;
mod release;
#[cfg(windows)]
mod win_ui;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
type Result<T> = std::result::Result<T, &'static str>;
fn command(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null());
    cmd
}
const DISK: &str = "空间不足或无法写入。请确认安装目录可用，并预留足够空间。";
const TRUST: &str = "无法确认文件来源、版本或签名。已停止安装，请改用官方渠道。";
const HEALTH: &str = "应用可能已安装，但还未确认启动。请稍后重新检查，不要重复安装。";
struct Workspace(PathBuf);
impl Workspace {
    fn new(root: &Path) -> Result<Self> {
        let p = root.join(format!(".abu-{}", uuid::Uuid::new_v4()));
        let b = fs::DirBuilder::new();
        #[cfg(unix)]
        let b = {
            use std::os::unix::fs::DirBuilderExt;
            let mut private = b;
            private.mode(0o700);
            private
        };
        b.create(&p).map_err(|_| DISK)?;
        Ok(Self(p))
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn main() {
    #[cfg(target_os = "macos")]
    assistant::run();
    #[cfg(windows)]
    win_ui::run();
}
