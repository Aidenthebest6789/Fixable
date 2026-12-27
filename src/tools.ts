import { $, invoke, esc, error, toast, confirmAction, record, Page } from "./ui";
import { formatTerminalOutput, repairElapsed } from "./repair-terminal";
type Tool = { id: string; name: string; command: string; description: string; changes?: boolean; input?: string; placeholder?: string; defaultValue?: string };
const groups: { title: string; tools: Tool[] }[] = [
    {
        title: "System File Checker", tools: [
            { id: "sfc_scan", name: "Scan and repair Windows files", command: "sfc /scannow", description: "Verify protected system files and repair issues when possible.", changes: true },
            { id: "sfc_verify", name: "Verify Windows files", command: "sfc /verifyonly", description: "Check protected system files without repair." },
            { id: "sfc_file_scan", name: "Repair a specific system file", command: "sfc /scanfile=<path>", description: "Check and repair one existing Windows file.", changes: true, input: "Windows system file path", placeholder: "C:\\Windows\\System32\\kernel32.dll" },
            { id: "sfc_file_verify", name: "Verify a specific system file", command: "sfc /verifyfile=<path>", description: "Check one file, without repair.", input: "Windows system file path", placeholder: "C:\\Windows\\System32\\kernel32.dll" },
            { id: "sfc_results", name: "Extract SFC report", command: 'findstr /c:"[SR]" %windir%\\Logs\\CBS\\CBS.log', description: "Capture matching CBS log lines; export to Desktop\\sfc_results.txt after review." }
        ]
    },
    {
        title: "Windows image (DISM)", tools: [
            { id: "dism_check", name: "Quick image health check", command: "DISM /Online /Cleanup-Image /CheckHealth", description: "Check whether corruption has already been detected." },
            { id: "dism_scan", name: "Deep image scan", command: "DISM /Online /Cleanup-Image /ScanHealth", description: "Analyze the Windows component store." },
            { id: "dism_restore", name: "Repair Windows image", command: "DISM /Online /Cleanup-Image /RestoreHealth", description: "Repair the image with configured sources, possibly Windows Update.", changes: true },
            { id: "dism_source", name: "Repair using a local source", command: "DISM /Online /Cleanup-Image /RestoreHealth /Source:<path> /LimitAccess", description: "Use a trusted matching mounted Windows image or local SxS folder; do not contact Windows Update.", changes: true, input: "Mounted Windows / sources\\sxs directory", placeholder: "C:\\mount\\windows" },
            { id: "dism_analyze", name: "Analyze component store size", command: "DISM /Online /Cleanup-Image /AnalyzeComponentStore", description: "Review component-store disk usage; does not remove files." },
            { id: "dism_drivers", name: "List third-party drivers", command: "DISM /Online /Get-Drivers /Format:Table", description: "Inspect installed driver packages." }
        ]
    },
    {
        title: "Disk checks and recovery", tools: [
            { id: "disk_scan", name: "Online NTFS scan", command: "chkdsk <drive> /scan", description: "Run an online NTFS file-system scan.", input: "Drive letter", defaultValue: "C:" },
            { id: "disk_check", name: "Read-only disk check", command: "chkdsk <drive>", description: "Report file-system status without a requested repair.", input: "Drive letter", defaultValue: "C:" },
            { id: "disk_repair", name: "Repair disk errors and check sectors", command: "chkdsk <drive> /f /r", description: "May take hours. Fixable refuses automatic dismount or restart scheduling; locked disks need a separate recovery step. Back up important data first.", changes: true, input: "Drive letter", defaultValue: "C:" },
            { id: "recovery_info", name: "Windows Recovery status", command: "reagentc /info", description: "Show WinRE configuration and status." },
            { id: "recovery_enable", name: "Enable Windows Recovery", command: "reagentc /enable", description: "Attempt to enable WinRE using the existing recovery image.", changes: true }
        ]
    },
    {
        title: "Network, drivers and power", tools: [
            { id: "dns_flush", name: "Flush DNS cache", command: "ipconfig /flushdns", description: "Clear the Windows DNS resolver cache.", changes: true },
            { id: "network_info", name: "Network configuration", command: "ipconfig /all", description: "Display local adapter configuration. Output may include IP and MAC addresses." },
            { id: "network_routes", name: "Network routes", command: "route print", description: "Show the current routing table." },
            { id: "power_sleep", name: "Available sleep states", command: "powercfg /a", description: "List supported power-saving states." },
            { id: "power_requests", name: "Power requests", command: "powercfg /requests", description: "Show programs or drivers preventing sleep." },
            { id: "driver_query", name: "Driver inventory", command: "driverquery /fo table", description: "List installed device drivers." }
        ]
    }
];
type Repair = {
    running: boolean; id: string; command: string;
    stdout: string | null; stderr: string | null;
    exit: number | null; error: string | null; revision: number; elapsed: number;
};
const LIVE_POLL_MS = 200;
const BACKGROUND_POLL_MS = 1000;

export const toolsPage: Page = {
    title: "System repair",
    icon: "✚",
    description: "Windows diagnostics and trusted repair commands",
    render(host) {
        host.innerHTML = `<div class="stack">
        <section class="card stack repair-terminal-card" id="repair-terminal-card">
            <div class="spread repair-terminal-heading">
                <div><h2>Repair terminal</h2><p class="muted">Live output from Windows maintenance commands.</p></div>
                <span id="repair-status" class="badge repair-status" data-state="idle" role="status">Connecting</span>
            </div>
            <div class="repair-terminal" aria-label="Integrated Windows repair terminal">
                <div class="repair-terminal-bar">
                    <div class="repair-terminal-title"><span class="repair-terminal-icon" aria-hidden="true">›_</span><span>Fixable terminal</span></div>
                    <div class="repair-terminal-meta"><span id="terminal-live" class="terminal-live" data-running="false">Ready</span><span id="repair-elapsed">00:00</span></div>
                </div>
                <div class="repair-terminal-prompt"><span aria-hidden="true">›</span><code id="command-line">Select a repair command below.</code></div>
                <pre id="out" class="output repair-terminal-output" tabindex="0" aria-label="Command output">No command has been run.</pre>
                <div class="repair-terminal-footer">
                    <label><input id="terminal-follow" type="checkbox" checked> Follow output</label>
                    <button id="terminal-bottom" type="button">Jump to latest ↓</button>
                </div>
            </div>
            <div class="row">
                <button id="copy-output" disabled>Copy output</button>
                <button id="export-sfc" disabled>Export SFC results</button>
                <button id="terminal-retry" hidden>Reconnect</button>
            </div>
            <small>Commands run in the background, without a separate Command Prompt window. Output appears as Windows sends it. Do not interrupt a repair in progress.</small>
        </section>
 <section class="card stack"><h2>Windows shortcuts</h2><div class="row">${[["update", "Windows Update"], ["security", "Windows Security"], ["network", "Network status"], ["troubleshoot", "Troubleshooting"], ["storage", "Storage settings"], ["recovery", "Recovery"]].map(([id, name]) => `<button data-shortcut="${id}">${name}</button>`).join("")}</div></section>
 ${groups.map(g => `<section class="card stack"><h2>${esc(g.title)}</h2>${g.tools.map(t => `<div class="list-row stack"><div class="spread"><div class="grow"><h3>${esc(t.name)}</h3><div class="command muted">${esc(t.command)}</div><p class="muted">${esc(t.description)}</p></div><button class="run-tool ${t.changes ? "" : "primary"}" data-tool="${t.id}">${t.changes ? "Review & run" : "Run"}</button></div>${t.input ? `<label class="field">${esc(t.input)}<input id="arg-${t.id}" placeholder="${esc(t.placeholder || "")}" value="${esc(t.defaultValue || "")}"></label>` : ""}</div>`).join("")}</section>`).join("")}
 <section class="card stack"><h2>Offline boot repair (WinRE)</h2><p class="notice">These commands belong in Windows Recovery Environment, not an elevated normal desktop. They can change boot records or boot configuration, and are not automatically executed by Fixable.</p><div class="stack">${[["bootrec /fixmbr", "Repair legacy MBR boot code."], ["bootrec /fixboot", "Write a new boot sector where appropriate."], ["bootrec /scanos", "Find Windows installations not in the BCD."], ["bootrec /rebuildbcd", "Rebuild boot configuration entries."]].map(([c, d]) => `<div><div class="command">${esc(c)}</div><small>${esc(d)}</small></div>`).join("")}</div><p class="muted">Use Windows Startup Repair first. Recovery commands depend on BIOS/UEFI configuration; prepare your backup and BitLocker recovery key before repairing startup.</p><div><button data-shortcut="recovery">Open Recovery settings</button></div></section></div>`;

        const terminal = $("repair-terminal-card");
        const out = $("out");
        const follow = $<HTMLInputElement>("terminal-follow");
        const status = $("repair-status");
        const command = $("command-line");
        const elapsed = $("repair-elapsed");
        const live = $("terminal-live");
        const retry = $<HTMLButtonElement>("terminal-retry");
        const copy = $<HTMLButtonElement>("copy-output");
        const exportButton = $<HTMLButtonElement>("export-sfc");
        const runButtons = [...host.querySelectorAll<HTMLButtonElement>(".run-tool")];
        let active = true, timer = 0, generation = 0;
        let starting = false, polling = false, pendingPoll = false, repairRunning = false;
        let revision: number | undefined, stdout = "", stderr = "";
        let lastId = "", lastExit: number | null = null, lastError: string | null = null;
        let wasRunning = false, startedAtLeastOnce = false;
        let transcript = "", currentCommand = "";

        function setStatus(state: string, label: string, running: boolean) {
            if (status.textContent !== label) status.textContent = label;
            status.dataset.state = state;
            live.dataset.running = String(running && state !== "error");
            live.textContent = state === "error" ? "Check status" : running ? "Live" : state === "idle" ? "Ready" : "Stopped";
        }
        function controls(locked: boolean) {
            for (const b of runButtons) b.disabled = locked;
            exportButton.disabled = locked || lastId !== "sfc_results" || lastError !== null || (lastExit !== 0 && lastExit !== 1);
        }
        function jumpToLatest() {
            out.scrollTop = out.scrollHeight;
        }
        function display(text: string, placeholder: string) {
            transcript = text;
            const next = text || placeholder;
            if (out.textContent !== next) {
                const previousTop = out.scrollTop;
                out.textContent = next;
                if (follow.checked) jumpToLatest();
                else out.scrollTop = previousTop;
            }
            copy.disabled = !currentCommand || !transcript;
        }
        function schedule(delay: number) {
            clearTimeout(timer);
            if (active) timer = window.setTimeout(() => void poll(), delay);
        }
        function requestPoll() {
            clearTimeout(timer);
            if (!active || starting) return;
            if (polling) pendingPoll = true;
            else void poll();
        }
        async function poll() {
            if (!active || starting || polling) return;
            const token = generation;
            polling = true;
            try {
                const r = await invoke<Repair>("repair_status", { revision: revision ?? null });
                if (!active || token !== generation || starting) return;
                const changed = revision !== r.revision;
                revision = r.revision;
                retry.hidden = true;
                repairRunning = r.running;
                lastId = r.id;
                lastExit = r.exit;
                lastError = r.error;
                if (r.stdout !== null) stdout = r.stdout;
                if (r.stderr !== null) stderr = r.stderr;
                if (r.id) {
                    startedAtLeastOnce = true;
                    currentCommand = r.command;
                    command.textContent = r.command;
                    elapsed.textContent = repairElapsed(r.elapsed);
                    if (changed || !transcript) {
                        const normal = formatTerminalOutput(stdout, r.id);
                        const errors = formatTerminalOutput(stderr, r.id);
                        display(normal + (errors ? (normal && !normal.endsWith("\n") ? "\n" : "") + "\n[Standard error]\n" + errors : "") +
                            (r.error ? "\n\n[Fixable] " + r.error : ""),
                            r.running ? "Waiting for Windows to send output…" : "The command produced no output.");
                    }
                    if (r.running) setStatus("running", "Running", true);
                    else if (r.error) setStatus("error", "Command error", false);
                    else if (r.exit === 0) setStatus("success", "Finished · exit 0", false);
                    else setStatus("warning", `Finished · exit ${r.exit ?? "unknown"}`, false);
                    if (!r.running) {
                        try {
                            if (sessionStorage.getItem("fixable-last-repair") !== String(r.revision)) {
                                record("System repair", r.command + " · " + (r.error || "exit " + String(r.exit)));
                                sessionStorage.setItem("fixable-last-repair", String(r.revision));
                            }
                        } catch { /* A storage error must not interrupt the live terminal. */ }
                        if (wasRunning) toast("Command finished. Review its actual output.");
                    }
                } else {
                    setStatus("idle", "Ready", false);
                    currentCommand = "";
                    command.textContent = "Select a repair command below.";
                    display("", "No command has been run.");
                }
                wasRunning = r.running;
                controls(r.running);
                // When idle, stop polling; restart on Run or when revisiting this page.
                if (r.running) schedule(document.hidden ? BACKGROUND_POLL_MS : LIVE_POLL_MS);
            } catch (e) {
                if (active && token === generation) {
                    setStatus("error", "Status unavailable", repairRunning);
                    retry.hidden = false;
                    // Do not permit another operation when the backend's state is unknown.
                    controls(true);
                    if (!startedAtLeastOnce) display("", "Unable to connect to the Windows repair runner. Use Reconnect.");
                    if (repairRunning || wasRunning) schedule(1500);
                }
            } finally {
                polling = false;
                if (pendingPoll) {
                    pendingPoll = false;
                    requestPoll();
                }
            }
        }

        controls(true);
        follow.onchange = () => { if (follow.checked) jumpToLatest(); };
        $("terminal-bottom").onclick = () => { follow.checked = true; jumpToLatest(); };
        // Reading older lines turns off automatic scrolling; Jump to latest resumes it.
        out.addEventListener("scroll", () => {
            if (out.scrollHeight - out.scrollTop - out.clientHeight > 48) follow.checked = false;
        }, { passive: true });
        retry.onclick = requestPoll;
        const onVisibility = () => { if (repairRunning && !document.hidden) requestPoll(); };
        document.addEventListener("visibilitychange", onVisibility);

        for (const b of host.querySelectorAll<HTMLButtonElement>("[data-shortcut]")) {
            b.onclick = () => void invoke("open_tool", { id: b.dataset.shortcut }).catch(e => toast(error(e)));
        }
        for (const b of runButtons) b.onclick = async () => {
            if (!active || starting || repairRunning || b.disabled) return;
            const t = groups.flatMap(g => g.tools).find(x => x.id === b.dataset.tool)!;
            const input = t.input ? $<HTMLInputElement>("arg-" + t.id).value : "";
            if (t.input && !input.trim()) { toast("Enter the requested path or drive letter."); return; }
            const preview = t.command.replace("<path>", input).replace("<drive>", input);
            // Lock even during confirmation to prevent two simultaneous Run clicks.
            starting = true;
            controls(true);
            try {
                if (t.changes && !await confirmAction("Run Windows maintenance?", `${preview}\n\n${t.description}\nDo not interrupt repair commands or power off while running.`)) return;
                if (!active) return;
                generation++;
                revision = undefined;
                clearTimeout(timer);
                stdout = stderr = "";
                transcript = "";
                lastError = null;
                lastId = "";
                lastExit = null;
                currentCommand = preview;
                command.textContent = preview;
                elapsed.textContent = "00:00";
                follow.checked = true;
                display("", "Starting command…");
                setStatus("running", "Starting", true);
                terminal.scrollIntoView({ block: "start", behavior: "instant" });
                await invoke("repair_start", { id: t.id, input, confirmed: !!t.changes });
                repairRunning = true;
                wasRunning = true;
                if (active) record("System repair started", t.name);
            } catch (e) {
                if (active) {
                    setStatus("error", "Could not start", false);
                    toast(error(e));
                }
            } finally {
                starting = false;
                if (active) requestPoll();
            }
        };
        copy.onclick = async () => {
            try { await navigator.clipboard.writeText(currentCommand + "\n\n" + transcript); toast("Terminal output copied"); }
            catch { toast("Copy not available. Select the output and press Ctrl+C."); }
        };
        exportButton.onclick = async () => {
            if (!await confirmAction("Save SFC report?", "Create sfc_results.txt on your Desktop. An existing file is never overwritten.")) return;
            try {
                const path = await invoke<string>("export_sfc_results", { confirmed: true });
                if (active) { toast("Saved: " + path); record("SFC report", "Exported to Desktop"); }
            } catch (e) { if (active) toast(error(e)); }
        };

        void poll();
        return () => {
            active = false;
            generation++;
            clearTimeout(timer);
            document.removeEventListener("visibilitychange", onVisibility);
        };
    }
};