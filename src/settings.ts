import installedReleaseNotes from "../Release note.md?raw";
import { logoUrl, $, esc, toast, confirmAction, record, Page, LogEntry, bytes } from "./ui";
import { REPOSITORY, automaticUpdates, setAutomaticUpdates, updateSnapshot, subscribeUpdates, checkForUpdates, installAvailableUpdate } from "./update-client";
export const settingsPage: Page = {
    title: "Settings", icon: "⚙", description: "Personalize Fixable and review activity", render(host) {
        const theme = localStorage.getItem("fixable-theme") || "light";
        host.innerHTML = `<div class="stack"><section class="card stack"><h2>Appearance</h2><label class="field">App theme <select id="theme"><option value="light" ${theme === "light" ? "selected" : ""}>Light</option><option value="dark" ${theme === "dark" ? "selected" : ""}>Dark</option><option value="system" ${theme === "system" ? "selected" : ""}>Follow Windows</option></select></label><p class="muted">Changes apply immediately.</p></section>
 <section class="card stack"><h2>Privacy and performance</h2><div class="list-row spread"><div><strong>Background service</strong><p class="muted">Fixable runs only when opened.</p></div><span class="badge">None</span></div><div class="list-row spread"><div><strong>Auto-start</strong><p class="muted">No startup entry is installed.</p></div><span class="badge">Off</span></div><div class="list-row spread"><div><strong>Telemetry</strong><p class="muted">No activity or PC data is uploaded.</p></div><span class="badge">Off</span></div><div class="list-row"><strong>Measure resource use</strong><p class="muted">Open Task Manager with Ctrl+Shift+Esc. Expand Fixable and WebView2, wait 30 seconds, record CPU and memory for 2 minutes, then minimize and repeat. The idle target is under 1% CPU; results depend on your PC.</p></div></section>
 <section class="card stack"><div class="spread"><h2>Activity log</h2><div class="row"><button id="copy-log">Copy log</button><button id="clear-log" class="danger">Clear log</button></div></div><p class="muted">Stored locally, up to 250 actions. Command output is not stored in this log.</p><div id="log"></div></section>
 <section class="card"><div class="row"><img src="${logoUrl}" width="42" height="42" alt=""><div><h2 id="about-version">Fixable</h2><p class="muted">Windows 10/11 · Rust / Tauri 2</p></div></div></section></div>`;
        const get = (): LogEntry[] => { try { const a: unknown = JSON.parse(localStorage.getItem("fixable-log") || "[]"); return Array.isArray(a) ? a : [] } catch { return [] } };
        function draw() { const log = get(); $("log").innerHTML = log.length ? `<div class="table-wrap"><table><thead><tr><th>Time</th><th>Action</th><th>Details</th></tr></thead><tbody>${log.map(l => `<tr><td>${esc(new Date(l.time).toLocaleString())}</td><td>${esc(l.action)}</td><td class="path">${esc(l.detail)}</td></tr>`).join("")}</tbody></table></div>` : "<p class='empty'>No logged actions yet.</p>" }
        $("theme").onchange = () => { const t = $<HTMLSelectElement>("theme").value; localStorage.setItem("fixable-theme", t); applyTheme(); record("Settings", "Theme changed to " + t); draw() };
        $("clear-log").onclick = async () => { if (await confirmAction("Clear activity history?", "This removes only Fixable's local activity log.")) { localStorage.removeItem("fixable-log"); draw(); toast("Activity log cleared") } };
        $("copy-log").onclick = async () => { try { await navigator.clipboard.writeText(get().map(l => l.time + " " + l.action + " — " + l.detail).join("\n")); toast("Activity log copied") } catch { toast("Clipboard not available") } };
        draw();
        return subscribeUpdates(() => { const v = updateSnapshot().current; $("about-version").textContent = v ? "Fixable " + v : "Fixable" });
    }
};
export function applyTheme() { const theme = localStorage.getItem("fixable-theme") || "light"; document.documentElement.dataset.theme = theme === "system" ? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light") : theme }
export const updatesPage: Page = {
    title: "Software updates", icon: "⟳", description: "Manage your Fixable version and install the latest stable release.", render(host) {
        host.innerHTML = `<div class="stack updates-layout">
 <section class="card update-hero">
  <div class="update-brand"><img src="${logoUrl}" alt=""><div><h2>Fixable</h2><p class="muted" id="installed-version">Reading version…</p></div><span class="badge update-channel">Stable</span></div>
  <div class="update-hero-content"><div><h2 id="update-headline">Check for updates</h2><p class="muted" id="update-description">Get the latest improvements, fixes and security updates.</p></div><button id="check-update" class="primary">Check for updates</button></div>
  <div id="update-progress" class="update-progress" hidden><div class="spread"><strong id="progress-label"></strong><span id="progress-value"></span></div><progress id="progress-bar" max="100" aria-label="Update download progress"></progress><small id="progress-detail"></small></div>
  <p id="update-note" class="update-note" role="status" aria-live="polite"></p>
 </section>
 <section class="card update-info"><h2>Version information</h2><dl class="update-facts">
  <div><dt>Installed version</dt><dd id="current-info">—</dd></div>
  <div><dt>Latest version</dt><dd id="latest-info">Not checked</dd></div>
  <div><dt>Release channel</dt><dd>Stable</dd></div>
  <div><dt>Platform</dt><dd>Windows 10 / 11 · x64</dd></div>
  <div><dt>Last checked</dt><dd id="checked-at">Not yet</dd></div>
  <div><dt>Download size</dt><dd id="update-size">—</dd></div>
 </dl></section>
 <section class="card stack"><div class="spread"><h2>Release notes</h2><span id="release-date" class="muted"></span></div><div id="release" class="release-notes muted">Reading release notes…</div></section>
 <section class="card stack"><h2>Update preferences</h2><label class="spread update-pref"><span><strong>Automatically check for updates</strong><p class="muted">Check every 10 minutes while Fixable is open and visible. Updates install only after you select Install update.</p></span><input type="checkbox" id="auto-updates" ${automaticUpdates() ? "checked" : ""}></label><div class="update-source"><strong>Official update source</strong><span class="muted">${esc(REPOSITORY)}</span><small>GitHub release immutability and SHA-256 checks are required before installation.</small></div></section></div>`;
        let lastRelease = "";
        function draw() {
            const s = updateSnapshot(), r = s.result, p = s.progress;
            $("installed-version").textContent = s.current ? "Version " + s.current : "Version unavailable";
            $("current-info").textContent = s.current ? "v" + s.current : "—";
            $("latest-info").textContent = r ? "v" + r.latest : s.failure ? "Unavailable" : "Not checked";
            $("checked-at").textContent = s.checkedAt ? new Date(s.checkedAt).toLocaleString() : "Not yet";
            $("update-size").textContent = r?.package ? bytes(r.package.size) : "—";
            const b = $<HTMLButtonElement>("check-update"); b.disabled = s.busy; b.textContent = s.installing ? "Updating…" : s.busy ? "Checking…" : r?.available && s.canInstall ? "Install update" : "Check for updates";
            $("update-headline").textContent = s.installing ? "Updating Fixable" : s.busy ? "Checking for updates" : s.failure ? "Update could not be completed" : r?.available ? "Fixable v" + r.latest + " is available" : r?.newer_version ? "Release is not ready" : r ? "You're up to date" : "Check for updates";
            $("update-description").textContent = s.installing ? "Keep Fixable open until the installer starts." : r?.available ? "Download and install the latest stable release directly in Fixable." : "Get the latest improvements, fixes and security updates.";
            $("update-note").textContent = s.failure || (!s.canInstall && s.setupReason ? s.setupReason : r?.newer_version && !r.available ? r.asset_issue || "Verified installer not available." : "Check for updates to find a published release. Select Install update to download and install it. Windows may show an installation or UAC dialog.");
            const panel = $("update-progress"); panel.hidden = !s.installing;
            if (p && s.installing) {
                const bar = $<HTMLProgressElement>("progress-bar"), pct = p.total ? Math.min(100, Math.round(p.downloaded * 100 / p.total)) : 0;
                const labels: Record<string, string> = { checking: "Checking immutable release", downloading: "Downloading update", verifying: "Verifying installer", installing: "Installing and restarting" };
                $("progress-label").textContent = labels[p.stage] || "Preparing update";
                $("progress-value").textContent = p.stage === "downloading" ? pct + "%" : "";
                if (p.stage === "downloading" && p.total) bar.value = pct; else bar.removeAttribute("value");
                $("progress-detail").textContent = p.stage === "downloading" ? bytes(p.downloaded) + " of " + bytes(p.total) : p.stage === "installing" ? "Fixable will close and reopen after the Windows installer finishes." : "Checking the official release and installer SHA-256.";
            }
            // Show bundled notes immediately (including offline); a successful check
            // displays the published newer version's release body from Release note.md.
            const remote = r?.newer_version ? r : null;
            const heading = remote ? "Fixable v" + remote.latest : s.current ? "Installed version · v" + s.current : "Installed version";
            const notes = remote ? remote.notes.trim() : installedReleaseNotes.trim();
            const key = JSON.stringify([heading, notes]);
            if (lastRelease !== key) { lastRelease = key; $("release").innerHTML = `<h3>${esc(heading)}</h3><pre>${esc(notes || "No release notes provided.")}</pre>` }
            $("release-date").textContent = remote?.published_at ? new Date(remote.published_at).toLocaleDateString() : "";
        }
        $("auto-updates").onchange = () => { const on = $<HTMLInputElement>("auto-updates").checked; setAutomaticUpdates(on); record("Settings", "Automatic update checks " + (on ? "enabled" : "disabled")) };
        $("check-update").onclick = () => { const s = updateSnapshot(); if (s.result?.available && s.canInstall) void installAvailableUpdate(); else void checkForUpdates(true) };
        return subscribeUpdates(draw)
    }
};