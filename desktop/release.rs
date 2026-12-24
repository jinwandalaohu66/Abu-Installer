use super::{command, platform, Result};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
pub const VERSION: &str = env!("ABU_VERSION");
pub const BUILD: &str = concat!(
    "AbuAI/",
    env!("ABU_VERSION"),
    " ",
    env!("ABU_BUILD_CHANNEL")
);
const GITHUB: &str =
    "https://github.com/Wangnov/codex-app-mirror/releases/latest/download/release-manifest.json";
const MIRROR: &str = "https://codexapp.agentsmirror.com/latest/";
pub const UNAVAILABLE: &str = "暂时无法获取可信版本。请检查网络，或使用下方官方渠道。";
const TTL: u64 = 30 * 60;

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub official: String,
    pub size: u64,
    pub digest: String,
    pub arch: String,
    #[cfg(target_os = "macos")]
    pub build: String,
    #[cfg(target_os = "macos")]
    pub minimum: String,
}
// A public release must be built from the project's own public, non-commercial repository.
// An unconfigured build does not contact the hosted mirror.
pub fn repo() -> Option<&'static str> {
    option_env!("ABU_PUBLIC_REPO").filter(|s| {
        s.split('/').count() == 2
            && s.split('/').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
                    && !part.starts_with('.')
            })
    })
}
fn agent(source: Option<&str>) -> String {
    match source {
        Some(r) => format!("AbuAI/{VERSION} (+https://github.com/{r}; open-source-noncommercial)"),
        None => format!("AbuAI-Local/{VERSION}"),
    }
}
pub fn curl() -> Command {
    let mut cmd = command(platform::curl());
    let ua = agent(repo());
    cmd.args([
        "-q",
        "-fLsS",
        "--max-redirs",
        "5",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "8",
        "--user-agent",
        &ua,
    ]);
    cmd
}
fn read(url: &str) -> Result<Value> {
    let output = curl()
        .args(["--max-time", "20", "--max-filesize", "2097152", url])
        .output()
        .map_err(|_| UNAVAILABLE)?;
    if !output.status.success() || output.stdout.len() > 2097152 {
        return Err(UNAVAILABLE);
    }
    serde_json::from_slice(&output.stdout).map_err(|_| UNAVAILABLE)
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn version(v: &str) -> Option<[u64; 4]> {
    let mut parts = [0; 4];
    let mut n = 0;
    for p in v.split('.') {
        if p.len() > 6 || p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(n)? = p.parse().ok()?;
        n += 1;
    }
    (n >= 2).then_some(parts)
}
pub fn is_update(tag: &str) -> bool {
    tag.strip_prefix('v').and_then(version) > version(VERSION)
}
pub fn cache_dir() -> Result<PathBuf> {
    #[cfg(windows)]
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(UNAVAILABLE)?)
        .join("AbuAI")
        .join("Cache");
    #[cfg(target_os = "macos")]
    let dir = PathBuf::from(std::env::var_os("HOME").ok_or(UNAVAILABLE)?)
        .join("Library/Caches/org.byabu.ai");
    if !dir.is_absolute() {
        return Err(UNAVAILABLE);
    }
    fs::create_dir_all(&dir).map_err(|_| UNAVAILABLE)?;
    Ok(dir)
}
fn recent(t: u64, stamp: u64) -> bool {
    stamp > 0 && t >= stamp && t - stamp < TTL
}
fn cached(dir: &Path, name: &str, url: &str) -> Result<Value> {
    // A per-feed lock and timestamp also throttle repeated launches and failed requests.
    let path = dir.join(name);
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path.with_extension("lock"))
        .map_err(|_| UNAVAILABLE)?;
    lock.try_lock().map_err(|_| UNAVAILABLE)?;
    let t = now();
    if let Ok(old) = fs::read(&path) {
        if let Ok(m) = serde_json::from_slice::<Value>(&old) {
            if recent(t, m["time"].as_u64().unwrap_or_default()) && m["url"] == url {
                return if m["data"].is_object() {
                    Ok(m["data"].clone())
                } else {
                    Err("上次版本请求失败。请在上次检查 30 分钟后再试，或使用官方入口。")
                };
            }
        }
    }
    fs::write(&path, json!({"time":t,"url":url}).to_string()).map_err(|_| UNAVAILABLE)?;
    let m = read(url)?;
    fs::write(path, json!({"time":t,"url":url,"data":m}).to_string()).map_err(|_| UNAVAILABLE)?;
    Ok(m)
}
pub fn new_helper() -> bool {
    let Some(r) = repo() else { return false };
    let Ok(dir) = cache_dir() else { return false };
    let Ok(m) = cached(
        &dir,
        "helper.json",
        &format!("https://api.github.com/repos/{r}/releases/latest"),
    ) else {
        return false;
    };
    m["prerelease"] == false && m["draft"] == false && m["tag_name"].as_str().is_some_and(is_update)
}
pub fn resolve() -> Result<Release> {
    let dir = cache_dir()?;
    choose(repo().is_some(), |live| {
        if live {
            let m = cached(&dir, "mirror.json", &format!("{MIRROR}manifest"))?;
            parse(&m, !cooling_down(&dir))
        } else {
            parse(&cached(&dir, "github.json", GITHUB)?, false)
        }
    })
}
fn choose<T>(enabled: bool, mut source: impl FnMut(bool) -> Result<T>) -> Result<T> {
    if enabled {
        if let Ok(v) = source(true) {
            return Ok(v);
        }
    }
    source(false)
}
pub fn cooling_down(dir: &Path) -> bool {
    let stamp = fs::read_to_string(dir.join("mirror-pause"))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_default();
    recent(now(), stamp)
}
pub fn pause_mirror() {
    if let Ok(path) = cache_dir() {
        let _ = fs::write(path.join("mirror-pause"), now().to_string());
    }
}
impl Release {
    pub fn mirrored(&self) -> bool {
        self.url.starts_with(MIRROR)
    }
    pub fn channel(&self) -> &'static str {
        if self.mirrored() {
            "公益镜像 · 按网络自动选路"
        } else {
            "官方直连 · OpenAI 原版安装包"
        }
    }
}
fn digest(s: &Value) -> Result<String> {
    s.as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or(UNAVAILABLE)
}
fn bytes(s: &Value) -> Result<u64> {
    s.as_u64()
        .filter(|n| (1..=2147483648).contains(n))
        .ok_or(UNAVAILABLE)
}
pub fn parse(m: &Value, live: bool) -> Result<Release> {
    if m["schemaVersion"] != 5
        || m["derived"]["prerelease"] != false
        || m["derived"]["publishLatest"] != true
    {
        return Err(UNAVAILABLE);
    }
    #[cfg(windows)]
    {
        let r = codex_win_engine::parse_manifest(&m.to_string()).map_err(|_| UNAVAILABLE)?;
        let a = r.download_architecture.as_deref().ok_or(UNAVAILABLE)?;
        if !matches!(a, "x64" | "arm64")
            || r.store_product_id.as_deref() != Some("9PLM9XGG6VKS")
            || r.package_identity.as_deref() != Some("OpenAI.Codex")
            || r.architecture.as_deref() != Some(a)
            || version(&r.package_version).is_none()
            || m["sources"]["windows"]["architectures"][a]["downloadable"] != true
            || r.package_moniker != format!("OpenAI.Codex_{}_{a}__2p2nqsd0c76g0", r.package_version)
        {
            return Err(UNAVAILABLE);
        }
        let digest =
            digest(&m["derived"]["latestChecksums"][format!("{}.Msix", r.package_moniker)])?;
        let size = bytes(&m["sources"]["windows"]["architectures"][a]["contentLength"])?;
        let official = format!("https://persistent.oaistatic.com/codex-app-prod/ChatGPT-{a}.msix");
        let url = if live {
            format!("{MIRROR}win-{a}")
        } else {
            official.clone()
        };
        Ok(Release {
            version: r.package_version,
            url,
            official,
            size,
            digest,
            arch: a.into(),
        })
    }
    #[cfg(target_os = "macos")]
    {
        let a = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        let p = &m["sources"]["macos"][a];
        let v = p["bundleShortVersion"].as_str().ok_or(UNAVAILABLE)?;
        let build = p["bundleVersion"]
            .as_str()
            .filter(|s| s.parse::<u64>().is_ok())
            .ok_or(UNAVAILABLE)?;
        let min = p["minimumSystemVersion"]
            .as_str()
            .filter(|s| version(s).is_some())
            .ok_or(UNAVAILABLE)?;
        if version(v).is_none()
            || p["bundleIdentifier"] != "com.openai.codex"
            || p["teamIdentifier"] != "2DC432GLL2"
            || p["downloadable"] != true
        {
            return Err(UNAVAILABLE);
        }
        let hash = digest(&p["sha256"])?;
        if digest(&m["derived"]["latestChecksums"][format!("Codex-mac-{a}.dmg")])? != hash {
            return Err(UNAVAILABLE);
        }
        let official =
            format!("https://persistent.oaistatic.com/codex-app-prod/ChatGPT-{v}-{a}.dmg");
        if p["url"] != official {
            return Err(UNAVAILABLE);
        }
        let url = if live {
            format!("{MIRROR}mac-{}", if a == "x64" { "intel" } else { "arm64" })
        } else {
            official.clone()
        };
        Ok(Release {
            version: v.into(),
            url,
            official,
            size: bytes(&p["contentLength"])?,
            digest: hash,
            arch: a.into(),
            build: build.into(),
            minimum: min.into(),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirror_first_without_github_dependency() {
        let mut calls = vec![];
        choose(true, |live| {
            calls.push(live);
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, [true]);
        calls.clear();
        choose(true, |live| {
            calls.push(live);
            if live {
                Err(UNAVAILABLE)
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(calls, [true, false]);
        calls.clear();
        assert!(choose::<()>(false, |live| {
            calls.push(live);
            Err(UNAVAILABLE)
        })
        .is_err());
        assert_eq!(calls, [false]);
        assert_eq!(
            agent(Some("owner/installer")),
            format!(
                "AbuAI/{VERSION} (+https://github.com/owner/installer; open-source-noncommercial)"
            )
        );
        assert!(!agent(None).contains("noncommercial"));
    }
    #[test]
    fn limits() {
        assert!(recent(3000, 1201));
        assert!(!recent(3000, 1200));
        assert!(!recent(3000, 3001));
        assert!(digest(&json!("x".repeat(64))).is_err());
        assert!(bytes(&json!(0)).is_err());
    }
    #[test]
    fn upgrades() {
        assert!(version("26.11.2") > version("26.9.21"));
        assert!(version("1.2/../x").is_none());
        assert!(!is_update("v9.0-preview"));
    }
    #[test]
    fn reject_unknown() {
        assert!(parse(&json!({"schemaVersion":6}), true).is_err())
    }
    #[test]
    fn live_sample_if_available() {
        let Ok(s) = fs::read("output/catalog/manifest.sample.json") else {
            return;
        };
        let mut m: Value = serde_json::from_slice(&s).unwrap();
        assert!(parse(&m, false)
            .unwrap()
            .url
            .starts_with("https://persistent.oaistatic.com/"));
        let selected = parse(&m, true).unwrap();
        assert!(selected.mirrored());
        assert_eq!(parse(&m, false).unwrap().url, selected.official);
        assert_eq!(parse(&m, false).unwrap().digest, selected.digest);
        m["derived"]["latestChecksums"] = json!({});
        assert!(parse(&m, true).is_err());
    }
}
