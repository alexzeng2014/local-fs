//! 自动更新 from this fork's own GitHub releases: `alexzeng2014/local-fs`.
//! A launch checks once (12s in) and every 12h: the latest release's tag names a
//! release number (`v0.2.1-local-fs.16`); newer than this build's [`RELEASE`],
//! its `local-fs-win-x64.exe` is fetched with curl into the app's data folder
//! and checked against the SHA256 the release notes carry. Nothing installs
//! under the user's hands: the next launch starts `apply_pending`, which runs
//! the fetched exe with `--local-fs-replace <this exe>`; that copy waits for
//! this process to exit, writes itself over it, and starts it again.
//!
//! Release builds only. Bump [`RELEASE`] in the same commit as the next tag,
//! or a copy will keep fetching a release it already is.

use std::path::{Path, PathBuf};
use std::time::Duration;

const REPO: &str = "alexzeng2014/local-fs";
const ASSET: &str = "local-fs-win-x64.exe";
/// The release this build came from: the number after the last `.` in the tag.
pub const RELEASE: u64 = 19;
const CHECK_EVERY: Duration = Duration::from_secs(12 * 3600);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    /// Downloaded and checked: 关于's card and the 更新 pill offer the restart.
    Ready { version: String, path: PathBuf, release: u64 },
    /// The restart is under way (the helper waits for this process to exit).
    Installing { version: String, path: PathBuf, release: u64 },
}

#[derive(Default)]
pub struct LocalUpdate {
    pub state: State,
}
impl gpui::Global for LocalUpdate {}

pub fn state(cx: &gpui::App) -> State { cx.try_global::<LocalUpdate>().map_or(State::Idle, |u| u.state.clone()) }

fn updates_dir() -> Option<PathBuf> { Some(dirs::data_local_dir()?.join("local-fs").join("updates")) }

/// `LOCAL_FS_NO_UPDATE=1` turns checking and installing off (a development copy, a test run).
fn disabled() -> bool { std::env::var_os("LOCAL_FS_NO_UPDATE").is_some() }

/// The version a tag names: `v1.0.0-local-fs.18` → `1.0.0`.
fn version_of(tag: &str) -> String {
    let rest = tag.strip_prefix('v').or_else(|| tag.strip_prefix('V')).unwrap_or(tag);
    rest.split("-local-fs").next().filter(|s| !s.is_empty()).unwrap_or(tag).to_string()
}

/// The release number in a tag like `v0.2.1-local-fs.16` (0 when it has none).
fn release_of(tag: &str) -> u64 {
    tag.rsplit('.').next().unwrap_or("").trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0)
}

/// The `SHA256：<hex>` line the release notes carry.
fn notes_sha(body: &str) -> Option<String> {
    let at = body.find("SHA256")?;
    let (_, rest) = body[at..].split_once('`')?;
    let (hash, _) = rest.split_once('`')?;
    let hash = hash.trim().to_ascii_lowercase();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

/// Fetch JSON (curl, so certificates and proxies are the system's).
fn fetch_json(url: &str) -> Option<serde_json::Value> {
    let out = std::process::Command::new("curl")
        .args(["-L", "--fail", "--silent", "--show-error", "--max-time", "45", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: local-fs-updater", url])
        .env_remove("SSL_CERT_FILE")
        .output().ok()?;
    if !out.status.success() { crate::logging::write(&format!("update: GitHub answered {} for {url}", out.status)); return None }
    serde_json::from_slice(&out.stdout).ok()
}

/// The newest release newer than this build: its tag, number, asset address and notes.
fn newest() -> Option<(String, u64, String, String)> {
    let v = fetch_json(&format!("https://api.github.com/repos/{REPO}/releases/latest"))?;
    let tag = v["tag_name"].as_str()?.to_string();
    let release = release_of(&tag);
    if release <= RELEASE { return None }
    let assets = v["assets"].as_array()?;
    let url = assets.iter().find(|a| a["name"].as_str() == Some(ASSET))?["browser_download_url"].as_str()?.to_string();
    let body = v["body"].as_str().unwrap_or_default().to_string();
    Some((tag, release, url, body))
}

fn sha256_of(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).ok()?;
    Some(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

/// Download the asset into `updates/<release>/local-fs.exe`, checked when the notes carry a SHA256.
fn fetch_release(tag: &str, release: u64, url: &str, body: &str) -> Option<PathBuf> {
    let dir = updates_dir()?.join(release.to_string());
    std::fs::create_dir_all(&dir).ok()?;
    let part = dir.join("local-fs.exe.part");
    let done = dir.join("local-fs.exe");
    crate::logging::write(&format!("update: fetching {tag} from {url}"));
    let out = std::process::Command::new("curl")
        .args(["-L", "--fail", "--silent", "--show-error", "--max-time", "300", "-o"]).arg(&part).arg(url)
        .env_remove("SSL_CERT_FILE")
        .output().ok()?;
    if !out.status.success() {
        crate::logging::write(&format!("update: download failed: {}", out.status));
        let _ = std::fs::remove_file(&part);
        return None;
    }
    if let Some(want) = notes_sha(body) {
        let got = sha256_of(&part)?;
        if got != want {
            crate::logging::write(&format!("update: {tag} has SHA256 {got}, notes say {want}: dropped"));
            let _ = std::fs::remove_file(&part);
            return None;
        }
    }
    std::fs::rename(&part, &done).ok()?;
    let _ = std::fs::write(dir.join("tag.txt"), tag);
    Some(done)
}

/// Remove downloaded releases this build no longer needs (anything not newer than it).
fn tidy() {
    let Some(dir) = updates_dir() else { return };
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().parse::<u64>().unwrap_or(0);
        if n <= RELEASE { let _ = std::fs::remove_dir_all(e.path()); }
    }
}

/// Check now (in the background) and every 12 hours; a newer build is left for the next launch.
pub fn init(cx: &mut gpui::App) {
    cx.set_global(LocalUpdate::default());
    if disabled() { return }
    tidy();
    if let Some((release, version, path)) = staged() {
        cx.global_mut::<LocalUpdate>().state = State::Ready { version, path, release };
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(12)).await;
        loop {
            let found = cx.background_executor().spawn(async { newest().and_then(|(tag, release, url, body)| fetch_release(&tag, release, &url, &body).map(|p| (version_of(&tag), release, p))) }).await;
            if let Some((version, release, path)) = found {
                cx.update(|cx| {
                    cx.global_mut::<LocalUpdate>().state = State::Ready { version: version.clone(), path: path.clone(), release };
                    cx.refresh_windows();
                    notify(cx, &version);
                });
            }
            cx.background_executor().timer(CHECK_EVERY).await;
        }
    }).detach();
}

/// The newest staged build newer than this one, if any: its release, version and exe.
fn staged() -> Option<(u64, String, PathBuf)> {
    let dir = updates_dir()?;
    let mut best: Option<(u64, PathBuf)> = None;
    for e in std::fs::read_dir(&dir).ok()?.flatten() {
        let Ok(n) = e.file_name().to_string_lossy().parse::<u64>() else { continue };
        if n <= RELEASE { continue; }
        let exe = e.path().join("local-fs.exe");
        if exe.is_file() && best.as_ref().is_none_or(|(b, _)| n > *b) { best = Some((n, e.path())); }
    }
    best.map(|(n, dir)| {
        let version = std::fs::read_to_string(dir.join("tag.txt")).ok().map(|t| version_of(t.trim())).unwrap_or_else(|| format!("local-fs.{n}"));
        (n, version, dir.join("local-fs.exe"))
    })
}

/// Tell the window a newer build is waiting.
fn notify(cx: &mut gpui::App, version: &str) {
    for handle in cx.windows() {
        let Some(ws) = handle.downcast::<crate::app::Workspace>() else { continue };
        let msg = format!("{} {version}（{}）", crate::settings::tr("新版本已下载，点击右上角「更新」重启完成", "A new version is downloaded; click Update by the sidebar to finish"), crate::settings::tr("打开的文档会先保存", "open documents are saved first"));
        let _ = ws.update(cx, |w, _window, cx| w.show_toast_kind(crate::ui::ToastKind::Info, &msg, cx));
        break;
    }
}

/// Before the window opens: a staged newer build starts this copy over (`--local-fs-replace`)
/// and this process leaves at once. True when it did (the caller returns).
pub fn apply_pending() -> bool {
    if disabled() { return false }
    let Some((_, _, path)) = staged() else { return false };
    let Ok(current) = std::env::current_exe() else { return false };
    match std::process::Command::new(&path).arg("--local-fs-replace").arg(&current).spawn() {
        Ok(_) => { crate::logging::write(&format!("update: {} starts to replace {}", path.display(), current.display())); true }
        Err(e) => { crate::logging::write(&format!("update: could not start {}: {e}", path.display())); false }
    }
}

/// 关于's 重启以更新 and the 更新 pill: start the staged build over this copy and quit through
/// the normal save path; the helper waits for this process, swaps it and starts it again. A
/// save that cannot finish (its dialog asks first) leaves this copy running and the offer up.
pub fn install(cx: &mut gpui::App) {
    let State::Ready { version, path, release } = state(cx) else { return };
    let Ok(current) = std::env::current_exe() else { return };
    match std::process::Command::new(&path).arg("--local-fs-replace").arg(&current).spawn() {
        Ok(_) => {
            crate::logging::write(&format!("update: restarting into {version} ({})", path.display()));
            cx.global_mut::<LocalUpdate>().state = State::Installing { version: version.clone(), path: path.clone(), release };
            cx.refresh_windows();
            // if the quit is cancelled (a failed save asks first), the helper gives up and the offer returns
            let (v, p, r) = (version, path, release);
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(70)).await;
                cx.update(|cx| {
                    if matches!(state(cx), State::Installing { release, .. } if release == r) {
                        cx.global_mut::<LocalUpdate>().state = State::Ready { version: v, path: p, release: r };
                        cx.refresh_windows();
                    }
                });
            }).detach();
            cx.defer(crate::app::quit);
        }
        Err(e) => crate::logging::write(&format!("update: could not start {}: {e}", path.display())),
    }
}

/// The replacement copy (`--local-fs-replace <target>`): wait for the old process to let go of
/// `target`, write this exe over it, and start it. Never returns.
pub fn replace_self(target: &Path) -> ! {
    let me = std::env::current_exe().unwrap_or_default();
    for _ in 0..240 {
        if std::fs::copy(&me, target).is_ok() {
            crate::logging::write(&format!("update: wrote {}", target.display()));
            let _ = std::process::Command::new(target).spawn();
            std::process::exit(0);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    crate::logging::write(&format!("update: could not replace {}", target.display()));
    std::process::exit(1);
}

/// `--local-fs-replace <target>` on the command line.
pub fn replace_arg() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--local-fs-replace" { return args.next().map(PathBuf::from); }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn tags_name_their_release() {
        assert_eq!(super::release_of("v0.2.1-local-fs.16"), 16);
        assert_eq!(super::release_of("v1"), 1);
        assert_eq!(super::release_of("nightly"), 0);
        assert_eq!(super::notes_sha("SHA256：`ce48e04dd7e22804821398ffbd3b739c76a243c1b71f9abe6f1a6057db57cf47`"), Some("ce48e04dd7e22804821398ffbd3b739c76a243c1b71f9abe6f1a6057db57cf47".into()));
        assert_eq!(super::notes_sha("no hash"), None);
    }
}
