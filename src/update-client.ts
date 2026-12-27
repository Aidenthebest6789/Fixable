import { invoke, error, toast, record } from "./ui";
export const REPOSITORY = "Aidenthebest6789/Fixable";
const CHECK_INTERVAL_MS = 10 * 60 * 1000, COOLDOWN_MS = 30 * 1000, FRESH_MS = 4 * 60 * 1000;
const AUTO_RETRY_MS = 60 * 1000;
export type Package = { name: string; size: number; sha256: string | null };
export type Update = { current: string; latest: string; available: boolean; newer_version: boolean; title: string; notes: string; published_at: string | null; release_tag: string; package: Package | null; asset_issue: string | null };
type Progress = { stage: string; version: string; downloaded: number; total: number };
type Info = { current: string; can_install: boolean; reason: string | null; auto_install: boolean; development: boolean };
type Snapshot = { current: string | null; development: boolean; canInstall: boolean; setupReason: string | null; busy: boolean; installing: boolean; downloading: boolean; ready: boolean; autoInstall: boolean; prefBusy: boolean; result: Update | null; failure: string | null; checkedAt: number | null; lastAttempt: number; progress: Progress | null };
const state: Snapshot = { current: null, development: false, canInstall: false, setupReason: null, busy: false, installing: false, downloading: false, ready: false, autoInstall: false, prefBusy: false, result: null, failure: null, checkedAt: null, lastAttempt: 0, progress: null };
const listeners = new Set<() => void>();
let started = false, notifiedVersion = "", autoRunning = false, autoRetryAt = 0;
function publish() { for (const l of listeners) l() }
export function updateSnapshot(): Readonly<Snapshot> { return state }
export function subscribeUpdates(l: () => void): () => void { listeners.add(l); l(); return () => { listeners.delete(l) } }
export function automaticUpdates() { try { const saved = localStorage.getItem("fixable-auto-updates"); return saved === "on" || (saved === null && state.autoInstall) } catch { return false } }
export function setAutomaticUpdates(on: boolean) { try { localStorage.setItem("fixable-auto-updates", on ? "on" : "off") } catch { } publish(); if (on) void automaticCheck() }
export async function setAutomaticInstall(on: boolean) {
    if (!state.canInstall || state.prefBusy) return;
    state.prefBusy = true; publish();
    try {
        state.autoInstall = await invoke<boolean>("set_auto_install", { enabled: on });
        record("Settings", "Automatic update installation " + (state.autoInstall ? "enabled" : "disabled"));
        if (state.autoInstall) { autoRetryAt = 0; if (!automaticUpdates()) setAutomaticUpdates(true) }
    } catch (e) { toast("Could not save update preference. " + error(e)) }
    finally { state.prefBusy = false; publish() }
    if (state.autoInstall) void automaticCheck();
}
export function cooldownSeconds() { return Math.max(0, Math.ceil((state.lastAttempt + COOLDOWN_MS - Date.now()) / 1000)) }
async function withProgress(action: () => Promise<void>, version: string) {
    let polling = false, done = false;
    const timer = window.setInterval(async () => {
        if (polling || done) return; polling = true;
        try {
            const p = await invoke<Progress | null>("update_progress");
            if (!done && (state.downloading || state.installing) && p && p.version === version && p.stage !== "failed") {
                state.progress = p; publish()
            }
        } catch { } finally { polling = false }
    }, 400);
    try { await action() } finally { done = true; clearInterval(timer) }
}
export async function downloadAvailableUpdate(automatic = false): Promise<boolean> {
    if (state.busy || state.ready) return state.ready;
    if (automatic && !state.autoInstall) return false;
    if (!state.checkedAt || Date.now() - state.checkedAt >= FRESH_MS) {
        await checkForUpdates(!automatic);
        if (!state.checkedAt || Date.now() - state.checkedAt >= FRESH_MS) return false;
    }
    const r = state.result;
    if (!r?.available || !state.canInstall || state.busy || (automatic && !state.autoInstall)) return false;
    state.busy = true; state.downloading = true; state.failure = null; state.progress = { stage: "checking", version: r.latest, downloaded: 0, total: r.package?.size || 0 }; publish();
    let success = false;
    try {
        await withProgress(async () => {
            const ready = await invoke<Progress>("download_update");
            if (ready.stage !== "ready" || ready.version !== r.latest) throw new Error("The verified download was not prepared.");
            state.progress = ready; state.ready = true; success = true;
            record("Updates", "Verified installer downloaded for v" + r.latest);
            if (!automatic) toast("Update downloaded. Select Restart to update when ready.");
        }, r.latest);
    } catch (e) {
        state.ready = false; state.progress = null;
        state.failure = error(e);
        if (!automatic) toast("Update not downloaded. " + state.failure);
        record("Updates", "Download not completed: " + state.failure);
    } finally { state.downloading = false; state.busy = false; publish() }
    return success;
}
export async function installAvailableUpdate(automatic = false): Promise<boolean> {
    if (state.busy || !state.ready || (automatic && !state.autoInstall)) return false;
    const r = state.result;
    const ready = state.progress;
    if (!r?.available || !state.canInstall || !ready || ready.stage !== "ready" || ready.version !== r.latest) return false;
    state.installing = true; state.busy = true; state.failure = null; publish();
    try {
        await withProgress(async () => {
            await invoke("install_update", { automatic });
            // The backend exits only after starting the verified installer.
            // Do NOT assign r.latest to state.current, even when the launch succeeds.
            state.progress = { stage: "installing", version: r.latest, downloaded: ready.total, total: ready.total }; publish();
        }, r.latest);
        return true;
    } catch (e) {
        state.failure = error(e); state.installing = false; state.busy = false;
        if (automatic && /cancel|approval|elevation/i.test(state.failure)) autoRetryAt = Date.now() + CHECK_INTERVAL_MS;
        try {
            const p = await invoke<Progress | null>("update_progress");
            state.ready = p?.stage === "ready" && p.version === r.latest;
            state.progress = state.ready ? p : null;
        } catch { state.ready = false; state.progress = null }
        if (!state.ready) { state.result = null; state.checkedAt = null; }
        record("Updates", "Installation not started: " + state.failure);
        if (!automatic) toast("Update not installed. " + state.failure);
        publish();
        return false;
    }
}
export async function checkForUpdates(manual = false) {
    if (state.busy || state.ready) { if (manual) toast(state.ready ? "An update is downloaded. Restart to install it." : "An update operation is already running."); return }
    const cooldown = cooldownSeconds();
    if (cooldown) { if (manual) toast("Please wait " + cooldown + " seconds before checking again."); return }
    state.busy = true; state.lastAttempt = Date.now(); state.result = null; state.failure = null; state.progress = null; state.checkedAt = null; publish();
    try {
        const r = await invoke<Update>("check_update");
        state.result = r;
        // The installed version can only come from get_update_info(), never from remote release metadata.
        state.checkedAt = Date.now();
        if (r.available) {
            if (r.latest !== notifiedVersion) { notifiedVersion = r.latest; toast("Fixable v" + r.latest + " is available. Open Software updates."); record("Updates", "New version available: " + r.latest) }
            if (manual && !state.canInstall) toast(state.setupReason || "Verified installation is unavailable.");
        } else if (manual) record("Updates", r.newer_version ? "Verified release assets not ready" : "No newer release");
    } catch (e) { state.failure = error(e); state.checkedAt = null; if (manual) record("Updates", "Check failed: " + state.failure) }
    finally { state.busy = false; publish() }
    if (manual) void automaticCheck();
}
async function visibleForAutomaticWork(): Promise<boolean> {
    if (!window.__TAURI__ || document.hidden) return false;
    try { return !await window.__TAURI__.window.getCurrentWindow().isMinimized() } catch { return false }
}
async function automaticCheck() {
    if (autoRunning || !window.__TAURI__ || document.hidden || state.busy) return;
    autoRunning = true;
    try {
        if (!await visibleForAutomaticWork()) return;
        // No automatic installation without an explicit enabled native preference.
        if (!state.ready && automaticUpdates() && (!state.lastAttempt || Date.now() - state.lastAttempt >= CHECK_INTERVAL_MS)) {
            await checkForUpdates(false);
        }
        if (!automaticUpdates() || !state.autoInstall || !state.canInstall || state.busy || !state.result?.available || Date.now() < autoRetryAt || !await visibleForAutomaticWork()) return;
        autoRetryAt = Date.now() + AUTO_RETRY_MS;
        // A maintenance gate rejects the operation while any repair/scan is running.
        if (!state.ready && !await downloadAvailableUpdate(true)) return;
        if (state.autoInstall && await visibleForAutomaticWork()) await installAvailableUpdate(true);
    } finally { autoRunning = false }
}
export function startUpdateChecks() {
    if (started) return; started = true;
    void invoke<Info>("get_update_info").then(i => {
        state.current = i.current; state.development = Boolean(i.development); state.canInstall = i.can_install; state.setupReason = i.reason;
        state.autoInstall = Boolean(i.auto_install); publish();
    }).catch(e => { state.setupReason = error(e); publish() });
    window.setTimeout(() => void automaticCheck(), 5000);
    // No frequent GitHub checks: the one-minute tick only retries safe opt-in
    // update work or checks when the ten-minute interval has actually elapsed.
    window.setInterval(() => void automaticCheck(), AUTO_RETRY_MS);
    document.addEventListener("visibilitychange", () => { if (!document.hidden) void automaticCheck() });
}