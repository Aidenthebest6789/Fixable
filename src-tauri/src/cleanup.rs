use crate::{cleanup_policy as policy, windows};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::SystemTime,
};
use tauri::State;
const REPARSE: u32 = 0x400;
const LIMIT: usize = 100_000;
const RESULT_LIMIT: usize = 5000;
static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
#[derive(Clone, Serialize)]
pub struct Entry {
    id: usize,
    path: String,
    bytes: u64,
    category: String,
    #[serde(skip)]
    file: PathBuf,
    #[serde(skip)]
    root: PathBuf,
    #[serde(skip)]
    modified: u64,
    #[serde(skip)]
    created: u64,
    #[serde(skip)]
    identity: Option<(u32, u64)>,
}
#[derive(Clone, Serialize, Default)]
pub struct ScanReport {
    running: bool,
    cancelled: bool,
    examined: usize,
    skipped: usize,
    truncated: bool,
    phase: String,
    error: Option<String>,
    mode: String,
    entries: Vec<Entry>,
}
#[derive(Default)]
pub struct ScanState {
    report: Mutex<ScanReport>,
    cancel: AtomicBool,
    action: Mutex<()>,
}
#[derive(Serialize)]
pub struct Progress {
    running: bool,
    cancelled: bool,
    examined: usize,
    skipped: usize,
    truncated: bool,
    phase: String,
    error: Option<String>,
    mode: String,
    found: usize,
}
fn plain(m: &Metadata) -> bool {
    m.file_attributes() & REPARSE == 0
}
fn safe_path(path: &Path) -> bool {
    path.is_absolute()
        && path
            .ancestors()
            .filter(|p| p.parent().is_some())
            .all(|p| fs::symlink_metadata(p).map(|m| plain(&m)).unwrap_or(false))
}
fn is_temp(p: &Path, m: &Metadata) -> bool {
    policy::temporary_name(p) && policy::old_enough(m.modified().ok(), SystemTime::now())
}
fn cache_file(p: &Path, m: &Metadata) -> bool {
    policy::http_cache_name(p) && policy::old_enough(m.modified().ok(), SystemTime::now())
}
fn cleanup_roots() -> Result<Vec<(PathBuf, String)>, String> {
    let l = windows::local()?;
    let mut roots = vec![(l.join("Temp"), "Temporary files".into())];
    for (vendor, location) in [
        ("Chrome", "Google\\Chrome\\User Data"),
        ("Edge", "Microsoft\\Edge\\User Data"),
    ] {
        let base = l.join(location);
        if !safe_path(&base) {
            continue;
        }
        if let Ok(ds) = fs::read_dir(base) {
            for d in ds.flatten() {
                let n = d.file_name().to_string_lossy().into_owned();
                if n == "Default"
                    || n.strip_prefix("Profile ")
                        .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                {
                    roots.push((
                        d.path().join("Cache").join("Cache_Data"),
                        format!("{vendor} HTTP cache"),
                    ));
                }
            }
        }
    }
    Ok(roots)
}
fn storage_root(input: &str) -> Result<PathBuf, String> {
    storage_root_for_profile(&windows::profile()?, input)
}
fn storage_root_for_profile(profile: &Path, input: &str) -> Result<PathBuf, String> {
    let raw = if input.trim().is_empty() {
        profile.join("Downloads")
    } else {
        PathBuf::from(input.trim())
    };
    if !safe_path(&raw) || !raw.is_dir() {
        return Err("Choose an existing, non-linked user folder".into());
    }
    let canonical = raw.canonicalize().map_err(|e| e.to_string())?;
    let permitted = [
        "Downloads",
        "Documents",
        "Desktop",
        "Pictures",
        "Music",
        "Videos",
    ]
    .iter()
    .filter_map(|n| {
        let known = profile.join(n);
        if safe_path(&known) && known.is_dir() {
            known.canonicalize().ok()
        } else {
            None
        }
    })
    .any(|p| canonical.starts_with(p));
    if !permitted {
        return Err("For safety, select a folder inside Downloads, Documents, Desktop, Pictures, Music or Videos in your user profile.".into());
    }
    Ok(raw)
}
#[derive(Serialize)]
pub struct StorageFolder {
    name: &'static str,
    path: String,
    recommended: bool,
}

fn storage_presets(profile: &Path) -> Vec<StorageFolder> {
    let mut folders = Vec::new();
    for name in ["Downloads", "Desktop", "Documents"] {
        let candidate = profile.join(name);
        let Some(path) = candidate.to_str() else {
            continue;
        };
        // Use the same path validation as an actual scan. In particular, do not
        // offer redirected/reparse-point or missing folders as ready to scan.
        if storage_root_for_profile(profile, path).is_ok() {
            folders.push(StorageFolder {
                name,
                path: path.to_owned(),
                recommended: folders.is_empty(),
            });
        }
    }
    folders
}

#[tauri::command]
pub async fn storage_folders() -> Result<Vec<StorageFolder>, String> {
    tauri::async_runtime::spawn_blocking(|| Ok(storage_presets(&windows::profile()?)))
        .await
        .map_err(|e| e.to_string())?
}

fn fingerprint(p: PathBuf, root: &Path, m: &Metadata, cat: &str) -> Entry {
    let identity = if cat == "Temporary files" || cat.ends_with("HTTP cache") {
        preview_identity(&p, m)
    } else {
        None
    };
    Entry {
        id: 0,
        path: p.to_string_lossy().into_owned(),
        bytes: m.len(),
        category: cat.into(),
        file: p,
        root: root.into(),
        modified: m.last_write_time(),
        created: m.creation_time(),
        identity,
    }
}
fn walk(root: &Path, cat: &str, mode: &str, min: u64, state: &ScanState, entries: &mut Vec<Entry>) {
    if !safe_path(root) {
        return;
    }
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        if state.cancel.load(Ordering::Relaxed) {
            break;
        }
        if !safe_path(&dir) {
            continue;
        }
        let read = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => {
                state.report.lock().unwrap().skipped += 1;
                continue;
            }
        };
        for item in read {
            if state.cancel.load(Ordering::Relaxed) {
                return;
            }
            {
                let mut report = state.report.lock().unwrap();
                if report.examined >= LIMIT {
                    report.truncated = true;
                    return;
                }
                report.examined += 1;
            }
            let item = match item {
                Ok(x) => x,
                Err(_) => {
                    state.report.lock().unwrap().skipped += 1;
                    continue;
                }
            };
            let p = item.path();
            let m = match fs::symlink_metadata(&p) {
                Ok(m) if plain(&m) => m,
                _ => {
                    state.report.lock().unwrap().skipped += 1;
                    continue;
                }
            };
            if m.is_dir() {
                dirs.push(p);
                continue;
            }
            if !m.is_file() {
                continue;
            }
            let eligible = match mode {
                "cleanup" => {
                    if cat == "Temporary files" {
                        is_temp(&p, &m)
                    } else {
                        cache_file(&p, &m)
                    }
                }
                "large" | "duplicates" => m.len() >= min,
                _ => false,
            };
            if eligible {
                let e = fingerprint(p, root, &m, cat);
                if mode == "cleanup" && e.identity.is_none() {
                    state.report.lock().unwrap().skipped += 1;
                    continue;
                }
                entries.push(e);
                if mode == "cleanup" && entries.len() >= RESULT_LIMIT {
                    state.report.lock().unwrap().truncated = true;
                    return;
                }
            }
        }
    }
}
fn digest(f: &Entry, cancel: &AtomicBool) -> io::Result<[u8; 32]> {
    if !safe_path(&f.file) {
        return Err(io::Error::other("Linked path"));
    }
    if !policy::in_root(&f.file, &f.root) {
        return Err(io::Error::other("Path outside scanned root"));
    }
    let mut ancestors: Vec<_> = f.file.ancestors().skip(1).collect();
    ancestors.reverse();
    let mut guards = vec![];
    for path in ancestors {
        let handle = OpenOptions::new()
            .access_mode(0x80)
            .share_mode(1)
            .custom_flags(0x02000000 | 0x00200000)
            .open(path)?;
        let metadata = handle.metadata()?;
        if !metadata.is_dir() || !plain(&metadata) {
            return Err(io::Error::other("Linked or non-directory ancestor"));
        }
        guards.push(handle);
    }
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(&f.file)?;
    let m = file.metadata()?;
    if !plain(&m)
        || !m.is_file()
        || m.len() != f.bytes
        || m.last_write_time() != f.modified
        || m.creation_time() != f.created
        || file_identity(&file).is_none()
    {
        return Err(io::Error::other("File changed or has links"));
    }
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("Cancelled"));
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let m = file.metadata()?;
    if m.len() != f.bytes || m.last_write_time() != f.modified {
        return Err(io::Error::other("File changed"));
    }
    Ok(hash.finalize().into())
}
fn duplicate_groups(entries: Vec<Entry>, state: &ScanState) -> Vec<Entry> {
    let mut sizes: HashMap<u64, Vec<Entry>> = HashMap::new();
    for e in entries {
        sizes.entry(e.bytes).or_default().push(e)
    }
    let mut by_hash: HashMap<[u8; 32], Vec<Entry>> = HashMap::new();
    for es in sizes.into_values().filter(|es| es.len() > 1) {
        for e in es {
            if state.cancel.load(Ordering::Relaxed) {
                return vec![];
            }
            match digest(&e, &state.cancel) {
                Ok(h) => by_hash.entry(h).or_default().push(e),
                Err(_) => state.report.lock().unwrap().skipped += 1,
            }
        }
    }
    let mut groups: Vec<Vec<Entry>> = by_hash.into_values().filter(|g| g.len() > 1).collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g[0].bytes));
    let mut out = vec![];
    for (i, g) in groups.into_iter().enumerate() {
        for mut e in g {
            e.category = format!("Match group {}", i + 1);
            out.push(e)
        }
    }
    out
}
#[tauri::command]
pub fn start_scan(
    gate: State<'_, Arc<crate::operation_gate::OperationGate>>,
    state: State<'_, Arc<ScanState>>,
    mode: String,
    folder: String,
    min_bytes: u64,
) -> Result<(), String> {
    if !["cleanup", "large", "duplicates"].contains(&mode.as_str()) {
        return Err("Unknown scan mode".into());
    }
    let permit = gate.inner().work()?;
    let s = state.inner().clone();
    let action = s.action.try_lock().map_err(|_| "Cleanup in progress")?;
    {
        let mut r = s.report.lock().map_err(|_| "Scan unavailable")?;
        if r.running {
            return Err("A scan is already running".into());
        }
        *r = ScanReport {
            running: true,
            mode: mode.clone(),
            phase: "Preparing".into(),
            ..Default::default()
        };
        s.cancel.store(false, Ordering::Relaxed);
    }
    drop(action);
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let result = (|| -> Result<Vec<Entry>, String> {
            let roots = if mode == "cleanup" {
                cleanup_roots()?
            } else {
                vec![(storage_root(&folder)?, "User files".into())]
            };
            let mut entries = vec![];
            s.report.lock().unwrap().phase = "Scanning files".into();
            for (root, cat) in roots {
                if s.cancel.load(Ordering::Relaxed) || s.report.lock().unwrap().truncated {
                    break;
                }
                walk(&root, &cat, &mode, min_bytes.max(1), &s, &mut entries);
            }
            if mode == "duplicates" && !s.cancel.load(Ordering::Relaxed) {
                s.report.lock().unwrap().phase = "Comparing SHA-256 file contents".into();
                entries = duplicate_groups(entries, &s);
            }
            if mode != "duplicates" {
                entries.sort_by_key(|e| std::cmp::Reverse(e.bytes))
            }
            if entries.len() > RESULT_LIMIT {
                s.report.lock().unwrap().truncated = true;
                entries.truncate(RESULT_LIMIT)
            }
            for e in entries.iter_mut() {
                e.id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            }
            Ok(entries)
        })();
        let mut r = s.report.lock().unwrap();
        r.running = false;
        r.cancelled = s.cancel.load(Ordering::Relaxed);
        r.phase = "Finished".into();
        match result {
            Ok(e) if !r.cancelled => r.entries = e,
            Ok(_) => {}
            Err(e) => r.error = Some(e),
        }
    });
    Ok(())
}
#[tauri::command]
pub fn scan_progress(state: State<'_, Arc<ScanState>>) -> Progress {
    let r = state.report.lock().unwrap();
    Progress {
        running: r.running,
        cancelled: r.cancelled,
        examined: r.examined,
        skipped: r.skipped,
        truncated: r.truncated,
        phase: r.phase.clone(),
        error: r.error.clone(),
        mode: r.mode.clone(),
        found: r.entries.len(),
    }
}
#[tauri::command]
pub fn scan_results(state: State<'_, Arc<ScanState>>) -> Result<ScanReport, String> {
    let r = state.report.lock().unwrap();
    if r.running {
        return Err("Scan is running".into());
    }
    Ok(r.clone())
}
#[tauri::command]
pub fn cancel_scan(state: State<'_, Arc<ScanState>>) {
    state.cancel.store(true, Ordering::Relaxed)
}
#[repr(C)]
struct FileInfo {
    attrs: u32,
    creation: [u32; 2],
    access: [u32; 2],
    write: [u32; 2],
    volume: u32,
    size_high: u32,
    size_low: u32,
    links: u32,
    index_high: u32,
    index_low: u32,
}
#[link(name = "kernel32")]
extern "system" {
    fn GetFileInformationByHandle(h: *mut std::ffi::c_void, info: *mut FileInfo) -> i32;
    fn SetFileInformationByHandle(
        h: *mut std::ffi::c_void,
        class: i32,
        info: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
}
fn file_identity(h: &File) -> Option<(u32, u64)> {
    let mut info: FileInfo = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(h.as_raw_handle(), &mut info) } == 0
        || info.links != 1
        || info.attrs & REPARSE != 0
    {
        return None;
    }
    Some((
        info.volume,
        ((info.index_high as u64) << 32) | info.index_low as u64,
    ))
}
fn preview_identity(p: &Path, m: &Metadata) -> Option<(u32, u64)> {
    let h = OpenOptions::new()
        .access_mode(0x80)
        .share_mode(7)
        .custom_flags(0x00200000)
        .open(p)
        .ok()?;
    let actual = h.metadata().ok()?;
    if !actual.is_file()
        || !plain(&actual)
        || !policy::unchanged(
            (m.len(), m.last_write_time(), m.creation_time()),
            (
                actual.len(),
                actual.last_write_time(),
                actual.creation_time(),
            ),
        )
    {
        return None;
    }
    file_identity(&h)
}
fn checked_delete(e: &Entry) -> Result<(), String> {
    if !policy::in_root(&e.file, &e.root) {
        return Err("Path not in scanned root".into());
    }
    // Hold every ancestor open without FILE_SHARE_DELETE. Refuse reparse points at each level.
    let mut ancestors: Vec<_> = e.file.ancestors().skip(1).collect();
    ancestors.reverse();
    let mut guards = vec![];
    for p in ancestors {
        let h = OpenOptions::new()
            .access_mode(0x80)
            .share_mode(3)
            .custom_flags(0x02000000 | 0x00200000)
            .open(p)
            .map_err(|x| x.to_string())?;
        let m = h.metadata().map_err(|x| x.to_string())?;
        if !m.is_dir() || !plain(&m) {
            return Err("Linked or non-directory ancestor".into());
        }
        guards.push(h);
    }
    let h = OpenOptions::new()
        .access_mode(0x10000 | 0x80)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(&e.file)
        .map_err(|x| x.to_string())?;
    let m = h.metadata().map_err(|x| x.to_string())?;
    if !plain(&m)
        || !m.is_file()
        || !policy::unchanged(
            (e.bytes, e.modified, e.created),
            (m.len(), m.last_write_time(), m.creation_time()),
        )
    {
        return Err("File changed since preview".into());
    }
    let eligible = if e.category == "Temporary files" {
        is_temp(&e.file, &m)
    } else {
        cache_file(&e.file, &m)
    };
    if !eligible {
        return Err("File does not meet cleanup policy".into());
    }
    if e.identity.is_none() || file_identity(&h) != e.identity {
        return Err("File identity changed or single-link identity unavailable".into());
    }
    // Delete via the verified handle, not a second name lookup.
    let yes: u8 = 1;
    if unsafe { SetFileInformationByHandle(h.as_raw_handle(), 4, &yes as *const u8 as *const _, 1) }
        == 0
    {
        return Err(io::Error::last_os_error().to_string());
    }
    drop(h);
    drop(guards);
    Ok(())
}
#[derive(Serialize)]
pub struct Deletion {
    deleted: usize,
    bytes: u64,
    errors: Vec<String>,
}
#[tauri::command]
pub async fn delete_selected(
    gate: State<'_, Arc<crate::operation_gate::OperationGate>>,
    state: State<'_, Arc<ScanState>>,
    ids: Vec<usize>,
    confirmed: bool,
) -> Result<Deletion, String> {
    if !confirmed || ids.is_empty() {
        return Err("Selection and confirmation required".into());
    }
    let s = state.inner().clone();
    let permit = gate.inner().work()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let _guard = s
            .action
            .try_lock()
            .map_err(|_| "Another cleanup is running")?;
        let entries = {
            let r = s.report.lock().unwrap();
            if r.running || r.cancelled || r.mode != "cleanup" {
                return Err("Run a fresh cleanup preview first".into());
            }
            let selected: HashSet<_> = ids.into_iter().collect();
            let es: Vec<_> = r
                .entries
                .iter()
                .filter(|e| selected.contains(&e.id))
                .cloned()
                .collect();
            if es.len() != selected.len() {
                return Err("Invalid selection".into());
            }
            es
        };
        let roots = cleanup_roots()?;
        let mut result = Deletion {
            deleted: 0,
            bytes: 0,
            errors: vec![],
        };
        let mut removed = HashSet::new();
        for e in entries {
            if !roots
                .iter()
                .any(|(root, cat)| root == &e.root && cat == &e.category)
            {
                result
                    .errors
                    .push(format!("{}: root no longer allowed", e.path));
                continue;
            }
            match checked_delete(&e) {
                Ok(()) => {
                    result.deleted += 1;
                    result.bytes += e.bytes;
                    removed.insert(e.id);
                }
                Err(x) => result.errors.push(format!("{}: {}", e.path, x)),
            }
        }
        s.report
            .lock()
            .unwrap()
            .entries
            .retain(|e| !removed.contains(&e.id));
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[derive(Serialize)]
pub struct Recycle {
    count: usize,
    bytes: u64,
    items: Vec<RecycleItem>,
}
#[derive(serde::Deserialize, Serialize)]
pub struct RecycleItem {
    name: String,
    path: String,
    bytes: u64,
}
#[tauri::command]
pub async fn recycle_preview() -> Result<Recycle, String> {
    tauri::async_runtime::spawn_blocking(||{
        let o=windows::powershell(r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new(); $ErrorActionPreference='Stop'; $s=New-Object -ComObject Shell.Application; $r=$s.Namespace(10); if($null -eq $r){throw 'Recycle Bin unavailable'}; $a=@($r.Items() | ForEach-Object { @{name=$_.Name;path=$_.Path;bytes=[long]$_.Size} }); ConvertTo-Json -InputObject $a -Compress"#)?;
        windows::output_error(&o)?;let items:Vec<RecycleItem>=serde_json::from_slice(&o.stdout).map_err(|e|e.to_string())?;
        Ok(Recycle{count:items.len(),bytes:items.iter().map(|i|i.bytes).sum(),items})
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub fn open_recycle() -> Result<(), String> {
    windows::shell_open("shell:RecycleBinFolder")
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "fixable-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn storage_presets_use_available_profile_folders_in_priority_order() {
        let p = fixture();
        fs::create_dir(p.join("Downloads")).unwrap();
        fs::create_dir(p.join("Desktop")).unwrap();
        fs::create_dir(p.join("Documents")).unwrap();
        let choices = storage_presets(&p);
        assert_eq!(
            choices.iter().map(|c| c.name).collect::<Vec<_>>(),
            vec!["Downloads", "Desktop", "Documents"]
        );
        assert!(choices[0].recommended);
        assert!(!choices[1].recommended && !choices[2].recommended);
        for choice in &choices {
            assert_eq!(PathBuf::from(&choice.path), p.join(choice.name));
            assert!(storage_root_for_profile(&p, &choice.path).is_ok());
        }
        fs::remove_dir_all(p).unwrap()
    }

    #[test]
    fn storage_presets_skip_missing_and_non_directory_paths() {
        let p = fixture();
        fs::write(p.join("Downloads"), b"not a folder").unwrap();
        fs::create_dir(p.join("Documents")).unwrap();
        let choices = storage_presets(&p);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].name, "Documents");
        assert!(choices[0].recommended);
        fs::remove_dir_all(p).unwrap()
    }

    #[test]
    fn custom_storage_stays_inside_allowed_user_folders() {
        let p = fixture();
        fs::create_dir_all(p.join("Pictures").join("Holiday")).unwrap();
        fs::create_dir(p.join("Other")).unwrap();
        assert!(
            storage_root_for_profile(&p, p.join("Pictures").join("Holiday").to_str().unwrap())
                .is_ok()
        );
        assert!(storage_root_for_profile(&p, p.join("Other").to_str().unwrap()).is_err());
        fs::remove_dir_all(p).unwrap()
    }

    #[test]
    fn scan_large_and_ignore_small() {
        let p = fixture();
        fs::write(p.join("small.txt"), b"x").unwrap();
        fs::write(p.join("large.txt"), b"123456").unwrap();
        let s = ScanState::default();
        let mut es = vec![];
        walk(&p, "test", "large", 4, &s, &mut es);
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].bytes, 6);
        fs::remove_dir_all(p).unwrap()
    }
    #[test]
    fn cancellation_stops_scan() {
        let p = fixture();
        fs::write(p.join("test.txt"), b"123").unwrap();
        let s = ScanState::default();
        s.cancel.store(true, Ordering::Relaxed);
        let mut es = vec![];
        walk(&p, "test", "large", 1, &s, &mut es);
        assert!(es.is_empty());
        fs::remove_dir_all(p).unwrap()
    }
    #[test]
    fn duplicate_hashes_not_just_size() {
        let p = fixture();
        for (n, b) in [("a", b"aaa"), ("b", b"aaa"), ("c", b"bbb")] {
            fs::write(p.join(n), b).unwrap()
        }
        let s = ScanState::default();
        let mut es = vec![];
        walk(&p, "test", "duplicates", 1, &s, &mut es);
        assert_eq!(duplicate_groups(es, &s).len(), 2);
        fs::remove_dir_all(p).unwrap()
    }
    #[test]
    fn deletion_rejects_documents_and_changed_file() {
        let p = fixture();
        let f = p.join("private.docx");
        fs::write(&f, b"secret").unwrap();
        let e = fingerprint(f.clone(), &p, &fs::metadata(&f).unwrap(), "Temporary files");
        assert!(checked_delete(&e).is_err());
        assert!(f.exists());
        fs::write(&f, b"changed").unwrap();
        assert!(checked_delete(&e).is_err());
        assert!(f.exists());
        fs::remove_dir_all(p).unwrap()
    }
    #[test]
    fn deletes_only_aged_temp_fixture() {
        let p = fixture();
        let f = p.join("disposable.tmp");
        fs::write(&f, b"test").unwrap();
        let h = OpenOptions::new().write(true).open(&f).unwrap();
        h.set_times(
            fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(8 * 86400)),
        )
        .unwrap();
        drop(h);
        let e = fingerprint(f.clone(), &p, &fs::metadata(&f).unwrap(), "Temporary files");
        checked_delete(&e).unwrap();
        assert!(!f.exists());
        fs::remove_dir_all(p).unwrap()
    }
    #[test]
    fn deletion_rejects_outside_root() {
        let p = fixture();
        let f = p.join("file.tmp");
        fs::write(&f, b"test").unwrap();
        let e = fingerprint(
            f.clone(),
            &p.join("not-root"),
            &fs::metadata(&f).unwrap(),
            "Temporary files",
        );
        assert!(checked_delete(&e).is_err());
        assert!(f.exists());
        fs::remove_dir_all(p).unwrap()
    }
}
