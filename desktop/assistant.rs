use super::{
    platform,
    release::{self, version, Release, VERSION},
    Result, Workspace, DISK, TRUST,
};
#[cfg(target_os = "macos")]
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::Path,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};
#[cfg(target_os = "macos")]
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
#[cfg(target_os = "macos")]
use wry::WebViewBuilder;

const NETWORK: &str = "下载中断，已保留本次进度。可继续下载，或改用官方渠道。";
const ROUTE: &str = "下载线路暂时不可用，请稍后再试或选择官方渠道。";
const LOCKED: &str = "另一份助手正在安装，请等待完成后重新检查。";
struct Job {
    dir: Workspace,
    r: Release,
    _lock: fs::File,
}
impl Job {
    fn new(r: &Release) -> Result<Self> {
        let base = release::cache_dir()?;
        let lock = release::exclusive(&base.join("install.lock"), DISK, LOCKED)?;
        platform::room(&base, r.size)?;
        Ok(Self {
            dir: Workspace::new(&base)?,
            r: r.clone(),
            _lock: lock,
        })
    }
    fn transfer(&self, path: &Path, pause: &AtomicBool, out: &dyn Fn(Value)) -> Result<bool> {
        let length = || fs::metadata(path).map(|m| m.len()).unwrap_or_default();
        let n = length();
        if n > self.r.size || path.is_symlink() {
            return Err(TRUST);
        }
        if n == self.r.size {
            return Ok(true);
        }
        let mut cmd = release::curl();
        cmd.args([
            "--max-time",
            "3600",
            "--speed-limit",
            "512",
            "--speed-time",
            "45",
            "--max-filesize",
            &self.r.size.to_string(),
        ]);
        if n > 0 {
            cmd.args(["--continue-at", "-"]);
        }
        let mut child = cmd
            .arg("--output")
            .arg(path)
            .arg(&self.r.url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| NETWORK)?;
        loop {
            let got = length();
            if got > self.r.size || pause.load(Ordering::Acquire) {
                let _ = child.kill();
                let _ = child.wait();
                return if got > self.r.size {
                    Err(TRUST)
                } else {
                    Ok(false)
                };
            }
            out(
                json!({"state":"downloading","phase":format!("已下载 {} / {} MB",got/1_000_000,self.r.size/1_000_000),"percent":got*100/self.r.size}),
            );
            match child.try_wait() {
                Ok(Some(status)) if status.success() && length() == self.r.size => return Ok(true),
                Ok(Some(status))
                    if matches!(status.code(), Some(18 | 28 | 55 | 56)) && length() > 0 =>
                {
                    return Err(NETWORK)
                }
                Ok(Some(status)) if matches!(status.code(), Some(23 | 26 | 27)) => {
                    return Err(DISK)
                }
                Ok(Some(status)) if matches!(status.code(), Some(33 | 63)) => return Err(TRUST),
                Ok(Some(_)) => return Err(ROUTE),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(DISK);
                }
                _ => thread::sleep(Duration::from_millis(250)),
            }
        }
    }
    fn run(&mut self, pause: &AtomicBool, out: &dyn Fn(Value)) -> Result<bool> {
        let path = self.dir.0.join(format!("ChatGPT.{}", platform::EXT));
        let first = self.transfer(&path, pause, out);
        let result = match first {
            Err(reason) if failover(self.r.mirrored(), reason) => {
                // Never retry a failing mirror in a loop or mix partial downloads from two sources.
                release::pause_mirror();
                self.r.url = self.r.official.clone();
                if path.exists() {
                    fs::remove_file(&path).map_err(|_| DISK)?
                }
                out(
                    json!({"channel":self.r.channel(),"log":"公益线路暂不可用，已停止请求。改用官方源，仍核验同一版本和 SHA-256。"}),
                );
                if pause.load(Ordering::Acquire) {
                    return Ok(false);
                }
                self.transfer(&path, pause, out)
            }
            result => result,
        };
        if !result? {
            return Ok(false);
        }
        let phase = |p: &str| out(json!({"state":p}));
        phase("verifying");
        let mut hash = Sha256::new();
        let mut f = fs::File::open(&path).map_err(|_| DISK)?;
        let mut buffer = vec![0; 256 * 1024];
        loop {
            let n = f.read(&mut buffer).map_err(|_| DISK)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        if hash
            .finalize()
            .iter()
            .map(|n| format!("{n:02x}"))
            .collect::<String>()
            != self.r.digest
        {
            return Err(TRUST);
        }
        out(json!({"log":"SHA-256 一致，正在核对发布者与应用身份"}));
        if pause.load(Ordering::Acquire) {
            return Ok(false);
        }
        platform::install(&path, &self.r, &phase)?;
        Ok(true)
    }
}
fn failover(mirror: bool, reason: &str) -> bool {
    mirror && reason == ROUTE
}
fn chan() -> &'static str {
    if release::repo().is_some() {
        "优先检查公益线路"
    } else {
        "官方直连 · 未连接公益镜像"
    }
}
fn info(send: &dyn Fn(Value)) -> Result<(Value, Option<Release>)> {
    let current = platform::installed()?;
    send(
        json!({"log":current.as_ref().map(|v|format!("已安装版本 {v}")).unwrap_or_else(||"未检测到现有安装".into()), "installed":current}),
    );
    send(json!({"log":"正在核对发布清单与处理器架构"}));
    let r = release::resolve(&|msg| send(json!({"log":msg})))?;
    send(json!({"channel":r.channel(),"log":r.channel()}));
    send(
        json!({"log":format!("可用版本 {} · {}",r.version,r.arch), "system":format!("{} · {}",platform::SYSTEM,r.arch),"latest":format!("{} · {} MB",r.version,(r.size+500000)/1000000)}),
    );
    let ready = current
        .as_ref()
        .is_none_or(|v| version(v) < version(&r.version));
    if ready {
        send(json!({"log":"检查系统兼容性、应用占用和安装权限"}));
        platform::preflight(&r)?;
        let base = release::cache_dir()?;
        platform::room(&base, r.size)?;
        send(json!({"log":"安装前检查完成，下载目录空间充足"}));
    }
    let note = if ready {
        "只安装桌面应用，不修改账号或系统安全设置。"
    } else {
        "已检测到相同或更高版本，无需重复安装。"
    };
    let m = json!({"state":if ready{"ready"}else{"done"},"latest":format!("{} · {} MB",r.version,(r.size+500000)/1_000_000),
        "installed":current,"system":format!("{} · {}",platform::SYSTEM,r.arch),"note":note});
    Ok((m, ready.then_some(r)))
}
// A retry may resume the same confirmed payload. A different release must
// return to the confirmation screen, even when the filename stayed the same.
fn resume_confirmed(previous: &str, candidate: Option<&str>) -> bool {
    candidate == Some(previous) && !previous.is_empty()
}
fn can_retry(command: &str, reason: &str) -> bool {
    matches!(command, "install" | "retry") && reason != TRUST && reason != super::HEALTH
}
pub(crate) fn worker(
    rx: mpsc::Receiver<String>,
    stop: Arc<AtomicBool>,
    send: impl Fn(Value) + Send + Clone + 'static,
) {
    let mut plan = None;
    let mut job: Option<Job> = None;
    let mut started = 0;
    let mut checked_helper = false;
    let mut retry_digest: Option<String> = None;
    for msg in rx {
        let result: Result<()> = (|| {
            match msg.as_str() {
                "check" => {
                    retry_digest = None;
                    job = None;
                    plan = None;
                    send(
                        json!({"state":"busy","log":format!("正在检查本机应用 · {}",release::BUILD),"channel":chan(),"build":format!("v{VERSION}"),"system":platform::SYSTEM,"installed":"","latest":""}),
                    );
                    if !checked_helper && release::repo().is_some() {
                        checked_helper = true;
                        let notify = send.clone();
                        // GitHub connectivity must never delay the user's app installation.
                        thread::spawn(move || {
                            if release::new_helper() {
                                notify(json!({"newHelper":true}));
                            }
                        });
                    }
                    let (status, r) = info(&send)?;
                    plan = r;
                    started = release::now();
                    send(status);
                }
                "install" | "retry" => {
                    if msg == "retry" {
                        let previous = retry_digest.take().ok_or("请先重新检查版本。")?;
                        send(json!({"state":"busy","log":"重新核对电脑与版本，准备重试"}));
                        let (status, candidate) = info(&send)?;
                        let unchanged = resume_confirmed(
                            &previous,
                            candidate.as_ref().map(|r| r.digest.as_str()),
                        );
                        plan = candidate;
                        started = release::now();
                        if !unchanged {
                            send(status);
                            return Ok(());
                        }
                    }
                    let r = plan.as_ref().ok_or("请先重新检查版本。")?;
                    if job.is_none() && release::now().abs_diff(started) >= 1800 {
                        return Err("上次检查已过期，请重新检查后安装。");
                    }
                    if stop.load(Ordering::Acquire) {
                        return Err("安装已停止。");
                    }
                    if job.is_none() {
                        job = Some(Job::new(r)?)
                    }
                    if !job.as_mut().unwrap().run(&stop, &send)? {
                        send(json!({"state":"paused","note":"关闭助手后将清理进度。"}));
                    } else {
                        send(
                            json!({"state":"done","installed":r.version,"note":"请使用自己的账号登录。"}),
                        );
                        job = None;
                        plan = None;
                    }
                }
                "open" => {
                    send(json!({"state":"health"}));
                    platform::open()?;
                    send(json!({"state":"done","note":"已请求打开 ChatGPT。"}))
                }
                "quit" => return Ok(()),
                _ => {}
            }
            Ok(())
        })();
        if msg == "quit" {
            send(json!({"state":"quit"}));
            break;
        }
        if let Err(e) = result {
            if e == NETWORK && job.is_some() {
                send(json!({"state":"paused","note":e}));
                continue;
            }
            retry_digest = if can_retry(&msg, e) {
                plan.as_ref().map(|r| r.digest.clone())
            } else {
                None
            };
            job = None;
            plan = None;
            let current = platform::installed().ok().flatten();
            send(
                json!({"state":"error","note":e,"installed":current,"retry":retry_digest.is_some()}),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    #[ignore = "manual CI, uses existing per-user cache and a single bounded range, never installs"]
    fn windows_line() {
        let emit = |v: Value| {
            if let Some(line) = v["log"].as_str() {
                println!("Preflight: {line}")
            }
        };
        let (state, plan) = info(&emit).expect("Windows preflight failed");
        assert_eq!(state["state"], "ready");
        let r = plan.expect("No package available");
        let _lock = release::exclusive(
            &release::cache_dir().unwrap().join("install.lock"),
            DISK,
            LOCKED,
        )
        .unwrap();
        println!("Windows ready: {} {} {} bytes", r.version, r.arch, r.size);
        assert!(r.mirrored(), "Source was unavailable, fallback selected");
        let out = release::curl()
            .args([
                "--max-time",
                "25",
                "--range",
                "0-4095",
                "--max-filesize",
                "4096",
                "--dump-header",
                "-",
                &r.url,
            ])
            .output()
            .unwrap();
        // Do not print headers, which may contain a temporary signed redirect.
        let body = out
            .stdout
            .len()
            .checked_sub(4096)
            .expect("No partial response");
        let head = String::from_utf8_lossy(&out.stdout[..body]).to_ascii_lowercase();
        assert!(out.status.success(), "Download failed");
        assert!(
            head.lines()
                .any(|s| s.trim() == format!("content-range: bytes 0-4095/{}", r.size)),
            "Unexpected package length"
        );
        assert_eq!(&out.stdout[body..body + 4], b"PK\x03\x04");
        println!("Windows MSIX: range and content length verified, no install");
    }
    #[test]
    fn one_fallback_only_for_unavailable_mirror() {
        assert!(failover(true, ROUTE));
        assert!(!failover(false, ROUTE));
        for reason in [NETWORK, TRUST, DISK, crate::HEALTH] {
            assert!(!failover(true, reason));
        }
    }
    #[test]
    fn retry_requires_same_confirmed_package() {
        assert!(resume_confirmed("previous", Some("previous")));
        assert!(!resume_confirmed("previous", Some("next")));
        assert!(!resume_confirmed("previous", None));
        assert!(!resume_confirmed("", Some("")));
    }
    #[test]
    fn retry_only_after_install_and_never_on_trust_or_uncertain_state() {
        assert!(can_retry("install", DISK));
        assert!(can_retry("retry", LOCKED));
        assert!(!can_retry("check", DISK));
        assert!(!can_retry("install", TRUST));
        assert!(!can_retry("retry", crate::HEALTH));
    }
}
#[cfg(target_os = "macos")]
fn html() -> String {
    include_str!("window.html")
        .replace(
            "<link rel=\"stylesheet\" href=\"window.css\">",
            &format!("<style>{}</style>", include_str!("window.css")),
        )
        .replace(
            "../assets/abu-icon.png",
            &format!(
                "data:image/png;base64,{}",
                STANDARD.encode(include_bytes!("../assets/abu-icon.png"))
            ),
        )
        .replace(
            "../assets/chatgpt.webp",
            &format!(
                "data:image/webp;base64,{}",
                STANDARD.encode(include_bytes!("../assets/chatgpt.webp"))
            ),
        )
        .replace(
            "<script src=\"window.js\"></script>",
            &format!("<script>{}</script>", include_str!("window.js")),
        )
}
#[cfg(target_os = "macos")]
pub fn run() {
    let events = EventLoopBuilder::<Value>::with_user_event().build();
    let proxy = events.create_proxy();
    let Ok(window) = WindowBuilder::new()
        .with_title("阿布 AI 助手")
        .with_resizable(true)
        .with_inner_size(LogicalSize::new(478., 694.))
        .with_min_inner_size(LogicalSize::new(358., 540.))
        .build(&events)
    else {
        platform::gui_error();
        return;
    };
    let (tx, rx) = mpsc::channel::<String>();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    thread::spawn(move || {
        worker(rx, flag, move |v| {
            let _ = proxy.send_event(v);
        })
    });
    let handle = tx.clone();
    let cancel = Arc::clone(&stop);
    let view = WebViewBuilder::new()
        .with_html(html())
        .with_devtools(false)
        .with_navigation_handler(|url| url == "about:blank")
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| match req.body().as_str() {
            "pause" => cancel.store(true, Ordering::Release),
            "check" | "install" | "retry" | "open" => {
                cancel.store(false, Ordering::Release);
                let _ = handle.send(req.body().clone());
            }
            "credit" => platform::browse("https://codexapp.agentsmirror.com/"),
            "contact" => platform::browse("mailto:abu@byabu.org?subject=Abu%20Mac"),
            "guide" => platform::browse("https://learn.chatgpt.com/docs/app"),
            "official" => platform::browse(platform::OFFICIAL),
            "update" => {
                if let Some(repo) = release::repo() {
                    platform::browse(&format!("https://github.com/{repo}/releases/latest"))
                }
            }
            _ => {}
        })
        .build(&window);
    let Ok(view) = view else {
        platform::gui_error();
        return;
    };
    let mut closing = false;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(v) if v["state"] == "quit" => *flow = ControlFlow::Exit,
            Event::UserEvent(v) => {
                let _ = view.evaluate_script(&format!("window.receive({v});"));
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } if !closing => {
                closing = true;
                stop.store(true, Ordering::Release);
                window.set_title("正在完成当前步骤，随后关闭…");
                if tx.send("quit".to_string()).is_err() {
                    *flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
