import { logoUrl, invoke, esc, bytes, bar, pct, error, Page } from "./ui";

interface Drive { name: string; total: number; free: number; read_rate: number; write_rate: number }
interface PerformanceSnapshot {
  cpu: number | null;
  cpu_status: "live" | "sampling" | "unavailable";
  memory: { used: number; total: number } | null;
}
interface IoSnapshot { rx: number; tx: number; disks: Drive[]; os: string; io_fresh: boolean }

const FAST_MS = 500;
const IO_MS = 5000;

// Each polling loop has at most one in-flight request. No timers or queued
// work survive page teardown, and hidden-window results never reach the UI.
function createPoller(
  period: number,
  read: (current: () => boolean) => Promise<number | void>,
  onError: (cause: unknown) => void,
  onSlow?: () => void,
) {
  let active = true, busy = false, timer = 0, slowTimer = 0, generation = 0, failures = 0;
  function schedule(delay: number) {
    clearTimeout(timer);
    if (active && !document.hidden) timer = window.setTimeout(tick, delay);
  }
  async function tick() {
    if (!active || busy || document.hidden) return;
    busy = true;
    const start = performance.now(), token = generation;
    const current = () => active && !document.hidden && token === generation;
    let next = period;
    slowTimer = onSlow ? window.setTimeout(() => { if (current()) onSlow(); }, 1500) : 0;
    try {
      const override = await read(current);
      if (current()) failures = 0;
      if (typeof override === "number") next = override;
    } catch (cause) {
      if (current()) {
        onError(cause);
        next = Math.min(15000, period * 2 ** Math.min(++failures, 5));
      }
    } finally {
      clearTimeout(slowTimer);
      busy = false;
      schedule(token === generation ? Math.max(period === FAST_MS ? 100 : 1000, next - (performance.now() - start)) : 0);
    }
  }
  return {
    restart() {
      generation++;
      failures = 0;
      clearTimeout(timer); clearTimeout(slowTimer);
      if (!busy && active && !document.hidden) void tick();
    },
    stop() { active = false; generation++; clearTimeout(timer); clearTimeout(slowTimer); },
  };
}

export const dashboard: Page = {
  title: "Dashboard", icon: "▦", description: "Your PC at a glance",
  render(host) {
    host.innerHTML = `<div class="stack">
      <section class="card hero"><div><div class="eyebrow">SYSTEM OVERVIEW</div><h2>Keep your PC running smoothly.</h2><p class="muted" id="os">Windows</p></div><img src="${logoUrl}" alt=""></section>
      <div class="spread"><h2>Live performance</h2><span class="badge" id="monitor-status">Sampling…</span></div>
      <div class="grid" id="metrics">
      <section class="card"><div class="spread"><h3>CPU usage</h3><span class="muted">Processor</span></div><div class="value" id="cpu-value">Sampling…</div><div id="cpu-bar">${bar(0)}</div><small id="cpu-detail">Measured processor busy time</small></section>
      <section class="card"><h3>Memory</h3><div class="value" id="ram-value">—</div><div id="ram-bar">${bar(0)}</div><small id="ram-detail">Reading physical memory…</small></section>
      <section class="card"><h3>Storage capacity</h3><div id="disk-detail">Reading storage…</div></section>
      <section class="card"><h3>Network activity</h3><div class="value" id="rx">Sampling…</div><small>Download</small><div class="value" id="tx" style="font-size:25px">—</div><small>Upload · aggregate interfaces</small></section></div>
      <section class="card"><h2>Health suggestions</h2><div id="suggestions" class="stack">Waiting for measurements.</div></section>
      <p class="muted">CPU and RAM readings update every 0.5 seconds while the dashboard is visible. Storage and network update separately every 5 seconds. Monitoring pauses when hidden, minimized or on another page.</p></div>`;
    const ids = ["os", "monitor-status", "cpu-value", "cpu-bar", "cpu-detail", "ram-value", "ram-bar", "ram-detail", "disk-detail", "rx", "tx", "suggestions"];
    const nodes = Object.fromEntries(ids.map(id => [id, host.querySelector<HTMLElement>(`#${id}`)!]));
    const set = (id: string, value: string) => {
      if (nodes[id].textContent !== value) nodes[id].textContent = value;
    };
    const htmlCache = new Map<string, string>();
    const html = (id: string, value: string) => {
      if (htmlCache.get(id) !== value) { nodes[id].innerHTML = value; htmlCache.set(id, value); }
    };
    const updateBar = (id: string, value: number | null) => {
      const gauge = nodes[id].firstElementChild!;
      const fill = gauge.firstElementChild as HTMLElement;
      if (value === null) {
        fill.style.visibility = "hidden";
        gauge.removeAttribute("aria-valuenow");
        gauge.setAttribute("aria-valuetext", "Reading unavailable");
        return;
      }
      fill.style.visibility = "visible";
      const n = pct(value).toFixed(1);
      const width = n + "%";
      if (fill.style.width !== width) fill.style.width = width;
      if (gauge.getAttribute("aria-valuenow") !== n) gauge.setAttribute("aria-valuenow", n);
      gauge.removeAttribute("aria-valuetext");
    };
    let cpu: number | null = null, ram: number | null = null;
    let disks: Drive[] | null = null, resetCpu = true;
    const suggestions = () => {
      const list: string[] = [];
      if (ram !== null && ram >= 85) list.push("Memory usage is high. Review running apps before closing anything.");
      if (cpu !== null && cpu >= 85) list.push("CPU usage is high at this moment. Review resource-intensive processes if it persists.");
      for (const d of disks ?? []) if (d.total && d.free / d.total < .1) list.push(`${d.name} has less than 10% free space. Review cleanup and large files.`);
      html("suggestions", list.length ? list.map(x => `<div class="notice">${esc(x)}</div>`).join("") :
        cpu === null || ram === null || disks === null ? "<p class='muted'>Waiting for current measurements.</p>" :
          "<p class='muted'>No resource-pressure suggestions from current measurements. This is not a full hardware or malware check.</p>");
    };
    const clearFast = (status: string) => {
      cpu = ram = null;
      resetCpu = true;
      set("cpu-value", "—"); set("ram-value", "—");
      set("cpu-detail", "Waiting for current processor measurements");
      set("ram-detail", "Waiting for current memory measurements");
      updateBar("cpu-bar", null); updateBar("ram-bar", null);
      set("monitor-status", status); suggestions();
    };
    const clearIo = (message: string) => {
      disks = null;
      html("disk-detail", `<p class="muted">${esc(message)}</p>`);
      set("rx", "—"); set("tx", "—"); suggestions();
    };
    updateBar("cpu-bar", null); updateBar("ram-bar", null);
    const fast = createPoller(FAST_MS, async current => {
      const started = performance.now();
      const reset = resetCpu;
      resetCpu = false;
      const s = await invoke<PerformanceSnapshot | null>("dashboard", { reset });
      if (!current()) return;
      if (!s) { clearFast("Paused"); return 1500; }
      if (performance.now() - started > 1500) { clearFast("Reading delayed"); return; }
      cpu = typeof s.cpu === "number" && Number.isFinite(s.cpu) ? pct(s.cpu) : null;
      const m = s.memory;
      ram = m && Number.isFinite(m.total) && Number.isFinite(m.used) && m.total > 0 ? pct(m.used / m.total * 100) : null;
      set("cpu-value", cpu === null ? (s.cpu_status === "sampling" ? "Sampling…" : "—") : cpu.toFixed(1) + "%");
      set("cpu-detail", cpu === null && s.cpu_status === "unavailable" ? "Windows CPU counter unavailable" : "Measured processor busy time");
      set("ram-value", ram === null ? "—" : ram.toFixed(1) + "%");
      set("ram-detail", ram !== null && m ? `${(m.used / 1073741824).toFixed(2)} of ${(m.total / 1073741824).toFixed(2)} GiB used` : "Windows memory reading unavailable");
      updateBar("cpu-bar", cpu); updateBar("ram-bar", ram);
      set("monitor-status", cpu !== null && ram !== null ? "Live · 0.5 sec" : s.cpu_status === "sampling" ? "Sampling CPU…" : "Reading unavailable");
      suggestions();
    }, cause => { clearFast("Retrying…"); set("cpu-detail", error(cause)); }, () => clearFast("Reading delayed"));

    const io = createPoller(IO_MS, async current => {
      const s = await invoke<IoSnapshot | null>("dashboard_io");
      if (!current()) return;
      if (!s) { clearIo("Monitoring paused"); return; }
      disks = s.disks;
      set("os", s.os);
      html("disk-detail", disks.length ? disks.map(d => `<div class="list-row"><div class="spread"><strong>${esc(d.name)}</strong><small>${bytes(d.free)} free</small></div>${bar(d.total ? (d.total - d.free) / d.total * 100 : 0)}<small>${bytes(d.total)} total${s.io_fresh ? " · Read " + bytes(d.read_rate) + "/s · Write " + bytes(d.write_rate) + "/s" : ""}</small></div>`).join("") : "<p class='muted'>No volumes reported.</p>");
      set("rx", s.io_fresh ? bytes(s.rx) + "/s" : "Sampling…");
      set("tx", s.io_fresh ? bytes(s.tx) + "/s" : "—");
      suggestions();
    }, cause => clearIo(error(cause)));

    function visibility() {
      if (document.hidden) { clearFast("Paused"); clearIo("Monitoring paused"); }
      else { resetCpu = true; set("monitor-status", "Sampling…"); }
      fast.restart(); io.restart();
    }
    document.addEventListener("visibilitychange", visibility);
    visibility();
    return () => { fast.stop(); io.stop(); document.removeEventListener("visibilitychange", visibility); };
  },
};