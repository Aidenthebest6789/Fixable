use crate::operation_gate::OperationGate;
use crate::update_policy::{
    interpret, same_candidate, verify_manifest, Asset, GithubRelease, Update, REPOSITORY,
};
use semver::Version;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
use std::{
    io::Read,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, State};
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY},
    RegKey,
};

const MAX_METADATA_BYTES: u64 = 4 * 1024 * 1024;
#[derive(Default)]
pub struct UpdateState {
    inner: Mutex<UpdateSession>,
}
impl UpdateState {
    pub fn discard_prepared(&self) {
        if let Ok(mut session) = self.inner.lock() {
            if !session.installing {
                session.prepared = None;
            }
        }
    }
}
#[derive(Default)]
struct UpdateSession {
    last: Option<Instant>,
    checking: bool,
    candidate: Option<(Update, Instant)>,
    installing: bool,
    prepared: Option<PreparedUpdate>,
    progress: Option<InstallProgress>,
}

fn fetch_latest() -> Result<Update, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Fixable-Update-Check")
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2026-03-10")
        .send()
        .map_err(|e| format!("Cannot reach GitHub: {e}"))?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Err("GitHub returned 404. Confirm the official repository is public and a stable release has been published. If publishing is in progress, wait for GitHub Actions to finish.".into());
    }
    if status.as_u16() == 403 || status.as_u16() == 429 {
        return Err(
            "GitHub is limiting update checks or the repository is unavailable. Try again later."
                .into(),
        );
    }
    if !status.is_success() {
        return Err(format!("GitHub returned HTTP {status}. Try again later."));
    }
    let mut data = Vec::new();
    response
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_METADATA_BYTES {
        return Err("GitHub release metadata is too large".into());
    }
    let release = serde_json::from_slice::<GithubRelease>(&data).map_err(|e| e.to_string())?;
    interpret(
        release,
        Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?,
    )
}
#[derive(Serialize)]
pub struct UpdateInfo {
    current: String,
    can_install: bool,
    reason: Option<String>,
    auto_install: bool,
    development: bool,
}
#[derive(Clone, Serialize)]
pub struct InstallProgress {
    stage: String,
    version: String,
    downloaded: u64,
    total: u64,
}
fn plain_dir(path: &Path) -> Result<(), String> {
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !m.is_dir() || m.file_attributes() & 0x400 != 0 {
        return Err("Installer location is not a normal protected directory.".into());
    }
    Ok(())
}
fn installation_dir() -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        return Err(
            "In-app installation is available in the installed release build, not cargo run."
                .into(),
        );
    }
    let root = RegKey::predef(HKEY_LOCAL_MACHINE);
    let pf = root
        .open_subkey_with_flags(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .map_err(|_| "Could not locate Program Files")?;
    let program_files: String = pf
        .get_value("ProgramFilesDir")
        .map_err(|_| "Could not locate Program Files")?;
    let dir = PathBuf::from(program_files).join("Fixable");
    if !dir.is_absolute() {
        return Err("Invalid installation location".into());
    }
    for ancestor in dir.ancestors() {
        plain_dir(ancestor)?;
    }
    let marker = root
        .open_subkey_with_flags(
            "SOFTWARE\\Fixable\\Installation",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .map_err(|_| "Install the first custom Fixable installer manually.")?;
    let kind: String = marker
        .get_value("InstallerKind")
        .map_err(|_| "Custom installer marker missing")?;
    if kind != "inno-v1" {
        return Err("Install the first custom Fixable installer manually.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let expected = dir.join("fixable.exe");
    let m = fs::symlink_metadata(&expected).map_err(|e| e.to_string())?;
    if !m.is_file()
        || m.file_attributes() & 0x400 != 0
        || !fs::canonicalize(&exe)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .eq_ignore_ascii_case(
                &fs::canonicalize(&expected)
                    .map_err(|e| e.to_string())?
                    .to_string_lossy(),
            )
    {
        return Err(
            "In-app updates require the official protected Program Files installation.".into(),
        );
    }
    Ok(dir)
}
#[tauri::command]
pub fn get_update_info() -> UpdateInfo {
    let reason = installation_dir().err();
    UpdateInfo {
        current: env!("CARGO_PKG_VERSION").into(),
        can_install: reason.is_none(),
        auto_install: reason.is_none() && auto_install_enabled(),
        development: cfg!(debug_assertions),
        reason,
    }
}
const AUTO_INSTALL_VALUE: &str = "AutoInstallUpdates";
fn auto_install_enabled() -> bool {
    // Per-user preference cannot authorize elevation.
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"SOFTWARE\Fixable")
        .and_then(|key| key.get_value::<u32,_>(AUTO_INSTALL_VALUE))
        .map(|value|value==1).unwrap_or(false)
}
#[tauri::command]
pub fn set_auto_install(enabled: bool) -> Result<bool,String> {
    installation_dir()?;
    let (key,_)=RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"SOFTWARE\Fixable")
        .map_err(|e|format!("Cannot save update preference: {e}"))?;
    key.set_value(AUTO_INSTALL_VALUE,&(if enabled{1u32}else{0u32}))
        .map_err(|e|e.to_string())?;
    Ok(enabled)
}
fn staging_dir() -> Result<PathBuf,String> {
    let dir=crate::windows::local()?.join("Fixable-Updates");
    for a in dir.parent().ok_or("Invalid update directory")?.ancestors(){plain_dir(a)?;}
    fs::create_dir(&dir).or_else(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{Ok(())}else{Err(e)}).map_err(|e|e.to_string())?;
    plain_dir(&dir)?;
    Ok(dir)
}
#[tauri::command]
pub async fn check_update(state: State<'_, Arc<UpdateState>>) -> Result<Update, String> {
    let s = state.inner().clone();
    {
        let mut session = s.inner.lock().map_err(|_| "Update state unavailable")?;
        if session.checking || session.installing {
            return Err("An update operation is already running".into());
        }
        if let Some(t) = session.last {
            let e = t.elapsed().as_secs();
            if e < 30 {
                return Err(format!(
                    "Please wait {} seconds before checking again.",
                    30 - e
                ));
            }
        }
        session.last = Some(Instant::now());
        session.checking = true;
        session.candidate = None;
    }
    let result = tauri::async_runtime::spawn_blocking(fetch_latest)
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    let mut session = s.inner.lock().map_err(|_| "Update state unavailable")?;
    session.checking = false;
    if let Ok(ref fresh) = result {
        if session.prepared.as_ref().is_some_and(|ready| same_candidate(&ready.release, fresh).is_err()) {
            session.prepared = None;
            session.progress = None;
        }
    }
    session.candidate = result
        .as_ref()
        .ok()
        .filter(|u| u.available)
        .map(|u| (u.clone(), Instant::now()));
    result
}
fn progress(s: &UpdateState, stage: &str, version: &str, downloaded: u64, total: u64) {
    if let Ok(mut session) = s.inner.lock() {
        session.progress = Some(InstallProgress {
            stage: stage.into(),
            version: version.into(),
            downloaded,
            total,
        });
    }
}
#[tauri::command]
pub fn update_progress(
    state: State<'_, Arc<UpdateState>>,
) -> Result<Option<InstallProgress>, String> {
    Ok(state
        .inner
        .lock()
        .map_err(|_| "Update state unavailable")?
        .progress
        .clone())
}
fn allowed_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443)
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}
fn response_for(asset: &Asset) -> Result<reqwest::blocking::Response, String> {
    let url = reqwest::Url::parse(&asset.url).map_err(|e| e.to_string())?;
    if !allowed_url(&url) {
        return Err("Unexpected installer URL".into());
    }
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 6 && allowed_url(a.url()) {
                a.follow()
            } else {
                a.error("Untrusted release redirect")
            }
        }))
        .user_agent("Fixable-Custom-Updater")
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(url)
        .send()
        .map_err(|e| format!("Download failed: {e}"))?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|n| n != asset.size) {
        return Err("Asset size does not match release metadata".into());
    }
    Ok(response)
}
fn stream_asset(
    asset: &Asset,
    mut out: impl Write,
    on_progress: impl Fn(u64),
) -> Result<(), String> {
    let mut response = response_for(asset)?;
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = response
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > asset.size {
            return Err("Download exceeds expected size".into());
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        on_progress(bytes);
    }
    if bytes != asset.size || format!("{:x}", hash.finalize()) != asset.sha256 {
        return Err("Incomplete download or SHA-256 mismatch. No installer launched.".into());
    }
    Ok(())
}
struct StagedInstaller {
    path: PathBuf,
    keep: bool,
}
impl Drop for StagedInstaller {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}
fn cache_cleanup(dir: &Path) {
    // Only our own named, ordinary staging EXEs in the protected installation directory.
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if let Some(rest) = name
                .strip_prefix(".fixable-update-")
                .and_then(|n| n.strip_suffix(".exe"))
            {
                if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                    if let Ok(m) = fs::symlink_metadata(e.path()) {
                        if m.is_file()
                            && m.file_attributes() & 0x400 == 0
                            && m.modified()
                                .ok()
                                .and_then(|t| t.elapsed().ok())
                                .is_some_and(|d| d > Duration::from_secs(24 * 3600))
                        {
                            let _ = fs::remove_file(e.path());
                        }
                    }
                }
            }
        }
    }
}
struct PreparedUpdate {
    release: Update,
    file: StagedInstaller,
}
fn download_verified(s: &UpdateState, candidate: &Update, dir: &Path, source: Option<&Path>) -> Result<PreparedUpdate, String> {
    let fresh = fetch_latest()?;
    same_candidate(candidate, &fresh)?;
    let p = &fresh.package.as_ref().ok_or("Missing release package")?;
    let mut manifest = Vec::with_capacity(p.manifest.size as usize);
    stream_asset(&p.manifest, &mut manifest, |_| {})?;
    verify_manifest(&fresh, &manifest)?;
    let signature = if let Some(asset) = &p.signature {
        let mut bytes = Vec::new();
        stream_asset(asset, &mut bytes, |_| {})?;
        Some(bytes)
    } else {None};
    crate::update_signature::verify(&manifest, signature.as_deref())?;
    cache_cleanup(dir);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let path = dir.join(format!(
        ".fixable-update-{}-{nonce}.exe",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(&path)
        .map_err(|e| format!("Cannot stage installer: {e}"))?;
    let staged = StagedInstaller {
        path: path.clone(),
        keep: false,
    };
    let size = p.installer.size;
    progress(s, "downloading", &fresh.latest, 0, size);
    // Never execute a user-writable file elevated. Copy verified bytes into
    // protected Program Files, or use the official download if unavailable.
    let downloaded = if let Some(mut input) = source.and_then(|path| verified_source(path,&p.installer).ok()) {
        use std::io::{Seek,SeekFrom};
        input.seek(SeekFrom::Start(0)).map_err(|e|e.to_string())
            .and_then(|_| std::io::copy(&mut input.take(size),&mut file).map_err(|e|e.to_string()))
            .and_then(|n| if n==size {Ok(())}else{Err("Staged copy incomplete".into())})
    }else{
        stream_asset(&p.installer,&mut file,|n|progress(s,"downloading",&fresh.latest,n,size))
    }.and_then(|_|file.sync_all().map_err(|e|e.to_string()));
    drop(file);
    downloaded?;
    progress(s, "verifying", &fresh.latest, size, size);
    // Verify the bytes that were actually written to disk, not only the network stream.
    let _verified = lock_verified_installer(&staged.path, &p.installer)?;
    drop(_verified);
    Ok(PreparedUpdate { release: fresh, file: staged })
}

fn lock_verified_installer(path: &Path, asset: &Asset) -> Result<fs::File, String> {
    // Open the final path without following reparse points and hold a
    // deny-write/delete sharing lock during validation and process creation.
    let mut locked = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(path)
        .map_err(|e| e.to_string())?;
    let m = locked.metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || m.file_attributes() & 0x400 != 0 || m.len() != asset.size {
        return Err("Staged installer was changed.".into());
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut locked, &mut hash).map_err(|e| e.to_string())?;
    if format!("{:x}", hash.finalize()) != asset.sha256 {
        return Err("Staged installer hash mismatch.".into());
    }
    Ok(locked)
}

fn verified_source(path:&Path,asset:&Asset)->Result<fs::File,String>{
    let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid staged name")?;
    let nonce=name.strip_prefix(".fixable-update-").and_then(|n|n.strip_suffix(".exe")).ok_or("Invalid staged name")?;
    if nonce.is_empty() || !nonce.bytes().all(|b|b.is_ascii_digit()||b==b'-') || !path.is_absolute()
        || path.to_string_lossy().starts_with(r"\\") || path.components().any(|c|matches!(c,std::path::Component::ParentDir))
        || path.parent().and_then(|p|p.file_name()).and_then(|v|v.to_str())!=Some("Fixable-Updates") {
        return Err("Unrecognized update cache path".into());
    }
    for a in path.parent().ok_or("Invalid cache path")?.ancestors(){plain_dir(a)?;}
    lock_verified_installer(path,asset)
}
pub fn run_elevated_update(args:&[std::ffi::OsString])->Result<(),String>{
    if args.len()!=3 {return Err("Invalid update helper arguments".into());}
    let version=args[1].to_str().ok_or("Invalid update version")?;
    let source=PathBuf::from(args[2].as_os_str());
    let dir=installation_dir()?;
    let fresh=fetch_latest()?;
    if !fresh.available || fresh.latest!=version {return Err("The release changed; reopen Fixable and check again.".into());}
    let s=UpdateState::default();
    let mut prepared=download_verified(&s,&fresh,&dir,Some(&source))?;
    launch_prepared(&s,&mut prepared,&dir,false)
}

fn launch_prepared(s: &UpdateState, prepared: &mut PreparedUpdate, dir: &Path, automatic: bool) -> Result<(), String> {
    if automatic && !auto_install_enabled() {
        return Err("Automatic installation is disabled. Choose Restart to update manually.".into());
    }
    let fresh = fetch_latest()?;
    same_candidate(&prepared.release, &fresh)?;
    let installer = &fresh.package.as_ref().ok_or("Missing release package")?.installer;
    let path = &prepared.file.path;
    if path.parent() != Some(dir) {
        return Err("Prepared installer is outside the expected staging directory.".into());
    }
    progress(s, "verifying", &fresh.latest, installer.size, installer.size);
    let locked = lock_verified_installer(path, installer)?;
    if automatic && !auto_install_enabled() {
        return Err("Automatic installation was switched off. Choose Restart to update manually.".into());
    }
    progress(s, "installing", &fresh.latest, installer.size, installer.size);
    if !crate::elevation::is_elevated().map_err(|e|e.to_string())? {
        let args=[std::ffi::OsString::from("--fixable-update-helper"),std::ffi::OsString::from(fresh.latest.as_str()),path.as_os_str().to_owned()];
        match crate::elevation::launch_admin(&args).map_err(|e|e.to_string())?{
            crate::elevation::Launch::Relaunched=>{prepared.file.keep=true;return Ok(());},
            _=>return Err("Administrator approval was cancelled. The verified download is still ready.".into())
        }
    }
    if path.parent()!=Some(installation_dir()?.as_path()){return Err("Elevated install requires protected staging".into());}
    Command::new(path)
        .current_dir(dir)
        .args([
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/SP-",
            "/FIXABLEUPDATE=1",
        ])
        .spawn()
        .map_err(|e| format!("Could not start the verified installer: {e}"))?;
    prepared.file.keep = true;
    drop(locked);
    Ok(())
}

#[tauri::command]
pub async fn download_update(
    state: State<'_, Arc<UpdateState>>,
    gate: State<'_, Arc<OperationGate>>,
) -> Result<InstallProgress, String> {
    installation_dir()?;
    let dir = staging_dir()?;
    let _permit = gate.inner().update()?;
    let s = state.inner().clone();
    let candidate = {
        let mut session = s.inner.lock().map_err(|_| "Update state unavailable")?;
        if session.installing || session.checking {
            return Err("An update operation is already running".into());
        }
        let (candidate, checked) = session.candidate.clone().ok_or("Check for updates first")?;
        if checked.elapsed() > Duration::from_secs(300) {
            return Err("Check for updates again before downloading".into());
        }
        if session.prepared.as_ref().is_some_and(|p| same_candidate(&p.release, &candidate).is_ok()) {
            let size = candidate.package.as_ref().ok_or("Missing release package")?.installer.size;
            let ready = InstallProgress { stage: "ready".into(), version: candidate.latest, downloaded: size, total: size };
            session.progress = Some(ready.clone());
            return Ok(ready);
        }
        session.prepared = None;
        session.installing = true;
        candidate
    };
    let size = candidate.package.as_ref().map(|p| p.installer.size).unwrap_or(0);
    progress(&s, "checking", &candidate.latest, 0, size);
    let worker = s.clone();
    let release = candidate.clone();
    let result = tauri::async_runtime::spawn_blocking(move || download_verified(&worker, &release, &dir,None))
        .await.map_err(|e| e.to_string()).and_then(|r| r);
    let mut session = s.inner.lock().map_err(|_| "Update state unavailable")?;
    session.installing = false;
    match result {
        Ok(prepared) => {
            let ready = InstallProgress { stage: "ready".into(), version: candidate.latest, downloaded: size, total: size };
            session.prepared = Some(prepared);
            session.progress = Some(ready.clone());
            Ok(ready)
        }
        Err(error) => {
            session.progress = Some(InstallProgress { stage: "failed".into(), version: candidate.latest, downloaded: 0, total: size });
            Err(error)
        }
    }
}
#[tauri::command]
pub async fn install_update(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, Arc<UpdateState>>,
    gate: State<'_, Arc<OperationGate>>,
    automatic: bool,
) -> Result<(), String> {
    if window.label()!="main"{return Err("Install updates from the main app.".into());}
    installation_dir()?;
    let dir = staging_dir()?;
    if automatic && !auto_install_enabled() {
        return Err("Automatic installation is disabled.".into());
    }
    // A running repair, scan or maintenance operation prevents restarting.
    let permit = gate.inner().update()?;
    let s = state.inner().clone();
    let mut prepared = {
        let mut session = s.inner.lock().map_err(|_| "Update state unavailable")?;
        if session.installing || session.checking {
            return Err("An update operation is already running".into());
        }
        let prepared = session.prepared.take().ok_or("Download and verify the update first.")?;
        session.installing = true;
        prepared
    };
    let version = prepared.release.latest.clone();
    let size = prepared.release.package.as_ref().map(|p| p.installer.size).unwrap_or(0);
    progress(&s, "checking", &version, size, size);
    let worker = s.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let result = launch_prepared(&worker, &mut prepared, &dir, automatic);
        (result, prepared)
    }).await.map_err(|e| e.to_string());
    match result {
        Ok((Ok(()), _prepared)) => {
            // The verified installer waits for Fixable's process mutex before
            // replacing the executable and reopening the new installed build.
            std::mem::forget(permit);
            app.exit(0);
            Ok(())
        }
        Ok((Err(error), prepared)) => {
            let mut session = s.inner.lock().map_err(|_| "Update state unavailable")?;
            session.installing = false;
            // Keep the staged file only in this process; it is rechecked on
            // every retry. A changed release/invalid hash must be downloaded anew.
            let invalid = error.contains("release changed") || error.contains("hash mismatch") || error.contains("installer was changed");
            if !invalid {
                session.prepared = Some(prepared);
                session.progress = Some(InstallProgress { stage: "ready".into(), version, downloaded: size, total: size });
            } else {
                session.candidate = None;
                session.progress = Some(InstallProgress { stage: "failed".into(), version, downloaded: 0, total: size });
            }
            Err(error)
        }
        Err(error) => {
            if let Ok(mut session) = s.inner.lock() {
                session.installing = false;
                session.progress = Some(InstallProgress { stage: "failed".into(), version, downloaded: 0, total: size });
            }
            Err(error)
        }
    }
}