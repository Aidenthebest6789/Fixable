import { $, invoke, esc, bytes, error, toast, confirmAction, record, Page } from "./ui";
type StorageFolder = { name: string; path: string; recommended: boolean };
type Entry = { id: number; path: string; bytes: number; category: string };
type Report = { running: boolean; cancelled: boolean; examined: number; skipped: number; truncated: boolean; phase: string; error: string | null; mode: string; entries: Entry[] };
type Progress = Omit<Report, "entries"> & { found: number };
type Recycle = { count: number; bytes: number; items: { name: string; path: string; bytes: number }[] };
const scanPage = (cleanup: boolean): Page => ({
  title: cleanup ? "Cleanup" : "Storage", icon: cleanup ? "◈" : "▤", description: cleanup ? "Review temporary files and caches" : "Find large files and identical contents", render(host) {
    host.innerHTML = `<div class="stack"><section class="card stack"><h2>${cleanup ? "Safe cleanup preview" : "Find files"}</h2><p class="muted">${cleanup ? "Scans old .tmp/.temp files and recognized Chrome/Edge HTTP cache entries at least 7 days old. No system directories, browser passwords or document deletion." : "Find large files or duplicate contents in your user folders. Storage scans are read-only."}</p>
    ${cleanup ? "" : `<label class="field" for="folder-choice">Folder path
      <select id="folder-choice" aria-describedby="folder-path" disabled>
        <option value="" selected>Loading folders…</option>
      </select>
      <small class="folder-path" id="folder-path" aria-live="polite">Finding your user folders.</small>
    </label>
    <label class="field" id="custom-folder-field" for="folder" hidden>Custom folder path
      <input id="folder" type="text" placeholder="C:\\Users\\you\\Downloads" autocomplete="off" spellcheck="false" disabled>
      <small>Enter a folder inside Downloads, Desktop, Documents, Pictures, Music or Videos in your user profile.</small>
    </label>
    <div class="row"><label class="field">Scan type<select id="mode"><option value="large">Large files</option><option value="duplicates">Duplicate contents (SHA-256)</option></select></label><label class="field">Minimum size (MB)<input type="number" id="size" min="1" max="1000000" value="10"></label></div>`}
    <div class="row"><button class="primary" id="scan" ${cleanup ? "" : "disabled"}>Scan now</button><button id="cancel-scan" disabled>Cancel scan</button><small id="scan-status" aria-live="polite">Ready</small></div></section>
    <section class="card stack"><div class="spread"><h2>Scan results</h2><span id="count" class="badge">No scan yet</span></div><div id="results" class="empty">Start a scan to see actual files.</div>${cleanup ? '<div class="actions"><button id="all">Select all shown</button><button id="delete" class="primary" disabled>Delete selected files</button></div>' : ""}</section>
    ${cleanup ? '<section class="card stack"><div class="spread"><h2>Recycle Bin</h2><button id="bin-scan">Preview contents</button></div><p class="muted">Review actual items and sizes. Windows manages final deletion to avoid deleting items that were not in the preview.</p><div id="bin-results"></div><div class="actions"><button id="bin-open">Open Recycle Bin</button></div></section>' : ""}</div>`;
    let active = true, timer = 0, entries: Entry[] = [], selection = new Set<number>(), scanning = false, doingDelete = false;
    let page = 0, truncated = false, foldersReady = cleanup;
    const customChoice = "custom";
    function selectedFolder(): string | null {
      if (cleanup) return "";
      if (!foldersReady) return null;
      const choice = $<HTMLSelectElement>("folder-choice").value;
      const path = choice === customChoice ? $<HTMLInputElement>("folder").value.trim() : choice;
      return path || null;
    }
    function refreshFolderChoice() {
      if (cleanup) return;
      const select = $<HTMLSelectElement>("folder-choice"), custom = select.value === customChoice;
      $("custom-folder-field").hidden = !custom;
      $<HTMLInputElement>("folder").disabled = !custom || scanning;
      if (foldersReady) $("folder-path").textContent = custom ? "Enter a custom folder below." : select.value;
      syncScanButton();
    }
    function syncScanButton() {
      $<HTMLButtonElement>("scan").disabled = scanning || doingDelete || selectedFolder() === null;
    }
    async function loadFolders() {
      const select = $<HTMLSelectElement>("folder-choice");
      let folders: StorageFolder[] = [];
      try { folders = await invoke<StorageFolder[]>("storage_folders") } catch (e) { if (active) toast("Folder presets unavailable: " + error(e)) }
      if (!active) return;
      select.replaceChildren();
      for (const folder of folders) {
        const option = document.createElement("option");
        option.value = folder.path;
        option.textContent = folder.name + (folder.recommended ? " (Recommended)" : "");
        select.append(option);
      }
      const custom = document.createElement("option");
      custom.value = customChoice; custom.textContent = "Custom folder…"; select.append(custom);
      select.value = folders.find(f => f.recommended)?.path ?? folders[0]?.path ?? customChoice;
      foldersReady = true;
      select.disabled = scanning;
      refreshFolderChoice();
    }
    const perPage = 150;
    function updateSelection() { if (cleanup) { $<HTMLButtonElement>("delete").disabled = !selection.size || doingDelete || scanning; $("selected-count").textContent = selection.size + " selected" } }
    function table(r: Report) { entries = r.entries; selection.clear(); page = 0; truncated = r.truncated; $("count").textContent = `${entries.length} files · ${bytes(entries.reduce((s, e) => s + e.bytes, 0))}`; draw() }
    function draw() {
      const max = Math.max(1, Math.ceil(entries.length / perPage)); page = Math.min(max - 1, Math.max(0, page)); const visible = entries.slice(page * perPage, (page + 1) * perPage);
      $("results").className = "stack"; $("results").innerHTML = (truncated ? '<p class="notice">Result or traversal limit reached. Scan a smaller folder for a complete result.</p>' : "") + (entries.length ? `<div class="table-wrap"><table><thead><tr>${cleanup ? "<th>Select</th>" : ""}<th>File</th><th>Size</th><th>Category</th></tr></thead><tbody>${visible.map(e => `<tr>${cleanup ? `<td><input type="checkbox" data-id="${e.id}" ${selection.has(e.id) ? "checked" : ""} aria-label="Select ${esc(e.path)}"></td>` : ""}<td class="path">${esc(e.path)}</td><td>${bytes(e.bytes)}</td><td>${esc(e.category)}</td></tr>`).join("")}</tbody></table></div><div class="spread"><small>Page ${page + 1} of ${max} ${cleanup ? ' · <span id="selected-count"></span>' : ""}</small><div class="row"><button id="prev-result" ${page === 0 ? "disabled" : ""}>Previous</button><button id="next-result" ${page === max - 1 ? "disabled" : ""}>Next</button></div></div>` : `<p class="empty">No matching files found.</p>${cleanup ? '<small id="selected-count"></small>' : ""}`);
      if (entries.length) { $("prev-result").onclick = () => { page--; draw() }; $("next-result").onclick = () => { page++; draw() } }
      if (cleanup) { for (const c of $("results").querySelectorAll<HTMLInputElement>("input")) c.onchange = () => { const id = Number(c.dataset.id); if (c.checked) selection.add(id); else selection.delete(id); updateSelection() }; updateSelection() }
    }
    const controls = (running: boolean) => {
      scanning = running; syncScanButton();
      $<HTMLButtonElement>("cancel-scan").disabled = !running;
      if (cleanup) $<HTMLButtonElement>("delete").disabled = running || !selection.size || doingDelete;
      else {
        $<HTMLSelectElement>("folder-choice").disabled = running || !foldersReady;
        $<HTMLSelectElement>("mode").disabled = running;
        $<HTMLInputElement>("size").disabled = running;
        refreshFolderChoice();
      }
    };
    async function poll() { if (!active) return; try { const p = await invoke<Progress>("scan_progress"); if (!active) return; controls(p.running); $("scan-status").textContent = p.running ? `${p.phase} · ${p.examined.toLocaleString()} examined · ${p.skipped} skipped` : p.cancelled ? "Cancelled" : p.error || `Finished · ${p.examined.toLocaleString()} examined · ${p.skipped} skipped`; if (p.running) { timer = window.setTimeout(poll, 500); return } if (!p.cancelled && !p.error && ((cleanup && p.mode === "cleanup") || (!cleanup && p.mode !== "cleanup" && p.mode))) { const r = await invoke<Report>("scan_results"); if (active) table(r) } } catch (e) { if (active) { controls(false); $("scan-status").textContent = error(e) } } }
    $("scan").onclick = async () => { const folder = selectedFolder(); if (folder === null || scanning || doingDelete) return; controls(true); entries = []; selection.clear(); $("results").textContent = "Preparing preview…"; $("count").textContent = "Scanning"; try { await invoke("start_scan", { mode: cleanup ? "cleanup" : $<HTMLSelectElement>("mode").value, folder, minBytes: cleanup ? 1 : Math.max(1, Number($<HTMLInputElement>("size").value) || 1) * 1048576 }); record(cleanup ? "Cleanup scan" : "Storage scan", "Scan started"); if (active) void poll() } catch (e) { if (active) { controls(false); toast(error(e)); void poll() } } };
    $("cancel-scan").onclick = () => { void invoke("cancel_scan").catch(e => toast(error(e))) };
    if (cleanup) {
      $("all").onclick = () => { if (scanning || doingDelete) return; const boxes = $("results").querySelectorAll<HTMLInputElement>("input"); const checked = [...boxes].some(c => !c.checked); for (const c of boxes) { c.checked = checked; if (checked) selection.add(Number(c.dataset.id)); else selection.delete(Number(c.dataset.id)) } if (boxes.length) updateSelection() };
      $("delete").onclick = async () => {
        const ids = [...selection]; const chosen = entries.filter(e => selection.has(e.id)); if (!ids.length || scanning || doingDelete) return; if (!await confirmAction("Permanently delete selected files?", `Delete ${ids.length} previewed files (${bytes(chosen.reduce((s, e) => s + e.bytes, 0))})? This cannot be undone. Changed, locked or linked files will be skipped.`)) return; doingDelete = true; controls(false);
        try { const r = await invoke<{ deleted: number; bytes: number; errors: string[] }>("delete_selected", { ids, confirmed: true }); record("Cleanup", `Deleted ${r.deleted} files; ${bytes(r.bytes)}; ${r.errors.length} skipped`); toast(`Removed ${r.deleted} files · ${bytes(r.bytes)}`); if (active) { await poll(); if (r.errors.length) { const el = document.createElement("pre"); el.className = "output"; el.textContent = r.errors.join("\n"); $("results").append(el) } } } catch (e) { toast(error(e)) } finally { doingDelete = false; if (active) controls(false) }
      };
      $("bin-scan").onclick = async () => { const b = $<HTMLButtonElement>("bin-scan"); b.disabled = true; $("bin-results").textContent = "Reading Recycle Bin…"; try { const r = await invoke<Recycle>("recycle_preview"); if (active) $("bin-results").innerHTML = `<strong>${r.count} items · ${bytes(r.bytes)} (Shell-reported)</strong><div class="table-wrap"><table><tbody>${r.items.map(i => `<tr><td class="path">${esc(i.name)}</td><td>${bytes(i.bytes)}</td></tr>`).join("")}</tbody></table></div>` } catch (e) { if (active) $("bin-results").textContent = error(e) } finally { b.disabled = false } };
      $("bin-open").onclick = () => void invoke("open_recycle").catch(e => toast(error(e)));
    }
    if (!cleanup) {
      $("folder-choice").onchange = () => refreshFolderChoice();
      $("folder").oninput = syncScanButton;
      void loadFolders();
    }
    void poll(); return () => { active = false; clearTimeout(timer) }
  }
});
export const cleanupPage = scanPage(true);
export const storagePage = scanPage(false);