import { invoke, error, toast, record } from "./ui";
export const REPOSITORY = "Aidenthebest6789/Fixable";
const CHECK_INTERVAL_MS = 10 * 60 * 1000, COOLDOWN_MS = 30 * 1000, FRESH_MS = 4 * 60 * 1000;
export type Package = { name: string; size: number; sha256: string | null };
export type Update = { current: string; latest: string; available: boolean; newer_version: boolean; title: string; notes: string; published_at: string | null; release_tag: string; package: Package | null; asset_issue: string | null };
type Progress = { stage: string; version: string; downloaded: number; total: number };
type Info = { current: string; can_install: boolean; reason: string | null };
type Snapshot = { current: string | null; canInstall: boolean; setupReason: string | null; busy: boolean; installing: boolean; result: Update | null; failure: string | null; checkedAt: number | null; lastAttempt: number; progress: Progress | null };
const state: Snapshot = { current: null, canInstall: false, setupReason: null, busy: false, installing: false, result: null, failure: null, checkedAt: null, lastAttempt: 0, progress: null };
const listeners = new Set<() => void>();
let started = false, notifiedVersion = "", autoRunning = false;
function publish() { for (const l of listeners) l() }
export function updateSnapshot(): Readonly<Snapshot> { return state }
export function subscribeUpdates(l: () => void): () => void { listeners.add(l); l(); return () => { listeners.delete(l) } }
export function automaticUpdates() { try { return localStorage.getItem("fixable-auto-updates") !== "off" } catch { return true } }
export function setAutomaticUpdates(on: boolean) { try { localStorage.setItem("fixable-auto-updates", on ? "on" : "off") } catch { } if (on) void automaticCheck() }
export function cooldownSeconds() { return Math.max(0, Math.ceil((state.lastAttempt + COOLDOWN_MS - Date.now()) / 1000)) }
export async function installAvailableUpdate() {
    if (state.busy) return;
    if (!state.checkedAt || Date.now() - state.checkedAt >= FRESH_MS) { toast("Release information expired. Checking again before installation."); await checkForUpdates(true); return }
    const r = state.result;
    if (!r?.available || !state.canInstall) { toast(state.setupReason || "Verified installation is unavailable."); return }
    state.installing = true; state.busy = true; state.failure = null; state.progress = { stage: "checking", version: r.latest, downloaded: 0, total: r.package?.size || 0 }; publish();
    record("Updates", "Starting verified update to " + r.latest);
    let polling = false;
    const timer = window.setInterval(async () => {
        if (polling) return; polling = true;
        try { const p = await invoke<Progress | null>("update_progress"); if (state.installing && p && p.version === r.latest && p.stage !== "failed") { state.progress = p; publish() } } catch { } finally { polling = false }
    }, 400);
    try {
        await invoke("install_update");
        state.progress = { stage: "installing", version: r.latest, downloaded: r.package?.size || 0, total: r.package?.size || 0 }; publish();
        // On Windows the successful call exits this process and the custom Inno Setup installer relaunches Fixable.
    } catch (e) {
        state.failure = error(e); state.installing = false; state.busy = false; state.progress = null;
        record("Updates", "Installation failed: " + state.failure); toast("Update not installed. " + state.failure); publish();
    } finally { clearInterval(timer) }
}
export async function checkForUpdates(manual = false) {
    if (state.busy) { if (manual) toast("An update operation is already running."); return }
    const cooldown = cooldownSeconds();
    if (cooldown) { if (manual) toast("Please wait " + cooldown + " seconds before checking again."); return }
    state.busy = true; state.lastAttempt = Date.now(); state.result = null; state.failure = null; state.progress = null; publish();

    try {
        const r = await invoke<Update>("check_update"); state.result = r; state.current = r.current; state.checkedAt = Date.now();
        if (r.available) {
            if (r.latest !== notifiedVersion) { notifiedVersion = r.latest; toast("Fixable v" + r.latest + " is available. Open Software updates."); record("Updates", "New version available: " + r.latest) }
            if (manual && !state.canInstall) toast(state.setupReason || "Verified installation is unavailable.");
        } else if (manual) record("Updates", r.newer_version ? "Verified release assets not ready" : "No newer release");
    } catch (e) { state.failure = error(e); if (manual) record("Updates", "Check failed: " + state.failure) }
    finally { state.checkedAt = Date.now(); state.busy = false; publish() }
}
async function automaticCheck() {
    if (autoRunning || !automaticUpdates() || !window.__TAURI__ || document.hidden || state.busy) return;
    if (state.lastAttempt && Date.now() - state.lastAttempt < CHECK_INTERVAL_MS) return;
    autoRunning = true;
    try { if (await window.__TAURI__.window.getCurrentWindow().isMinimized()) return; if (automaticUpdates() && !document.hidden) await checkForUpdates(false) } catch { } finally { autoRunning = false }
}
export function startUpdateChecks() {
    if (started) return; started = true;
    void invoke<Info>("get_update_info").then(i => { state.current = i.current; state.canInstall = i.can_install; state.setupReason = i.reason; publish() }).catch(e => { state.setupReason = error(e); publish() });
    window.setTimeout(() => void automaticCheck(), 5000);
    window.setInterval(() => void automaticCheck(), CHECK_INTERVAL_MS);
    document.addEventListener("visibilitychange", () => { if (!document.hidden) void automaticCheck() });
}