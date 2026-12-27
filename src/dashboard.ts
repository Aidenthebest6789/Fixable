import { logoUrl, invoke, esc, bytes, bar, pct, toast, Page } from "./ui";
import { monitor, subscribeMonitor, metricValues, Metric, ResourceMetric, networkLabel, uptime, temperature, temperatureSensor, driveRows, driveTemperature, checkDriveHealth, toggleOverlay, networkUtilization } from "./monitor";
import { driveStatus, mergeDriveRows, sensorKind, validTemp, DiskReading } from "./health-policy";
const labels: Record<Metric, string> = { cpu: "CPU", ram: "Memory", gpu: "GPU", disk: "Disk activity", network: "Network", cpuTemp: "CPU temp", gpuTemp: "GPU temp", driveTemp: "Drive temp" };
const colors: Record<Metric, string> = { cpu: "#f36a37", ram: "#e79a47", gpu: "#7c8eda", disk: "#4c9f91", network: "#5d91d4", cpuTemp: "#f36a37", gpuTemp: "#7c8eda", driveTemp: "#4c9f91" };
const metrics: ResourceMetric[] = ["cpu", "ram", "gpu", "disk", "network"];
const historyMetrics = Object.keys(labels) as Metric[];
const metricUnit = (m: Metric) => m === "network" ? " Mbps" : m.endsWith("Temp") ? "°C" : "%";
const ramType: Record<number, string> = { 20: "DDR", 21: "DDR2", 24: "DDR3", 26: "DDR4", 27: "LPDDR", 28: "LPDDR2", 29: "LPDDR3", 30: "LPDDR4", 34: "DDR5", 35: "LPDDR5", 36: "HBM3" };
function commandLink(section: string) { window.dispatchEvent(new CustomEvent("fixable-navigate", { detail: section })) }
const val = (n: number | null, unit: string) => n === null || !Number.isFinite(n) ? "—" : n.toFixed(1) + unit;
function updateText(node: HTMLElement, value: string) { if (node.textContent !== value) node.textContent = value }
export const dashboard: Page = {
  title: "Dashboard", icon: "▦", description: "Your PC at a glance",
  render(host) {
    host.innerHTML = `<div class="stack dash-stack">
  <section class="card hero compact-hero"><div><div class="eyebrow">SYSTEM OVERVIEW</div><h2>Keep your PC running smoothly.</h2><p class="muted" id="os">Windows</p><div class="row system-actions"><button id="advanced" aria-expanded="false">Advanced System Overview <span>⌄</span></button><span id="uptime" class="muted"></span></div></div><img src="${logoUrl}" alt=""></section>
  <section id="advanced-panel" class="card advanced-panel" hidden><div class="hardware-grid" id="advanced-info">Reading hardware…</div></section>
  <section class="card stack performance-card"><div class="spread"><div><h2>Live performance</h2><small class="muted">Current resource usage</small></div><div class="row"><span class="badge" id="monitor-status">Sampling…</span><button id="overlay">Performance overlay</button></div></div>
  <div class="gauges">${metrics.map(m => `<div class="gauge-unit"><div id="ring-${m}" class="gauge-ring" style="--gauge-color:${colors[m]};--amount:0%" role="img" aria-label="${labels[m]} unavailable"><div class="gauge-core"><strong id="value-${m}">—</strong><small id="unit-${m}">${m === "network" ? "Mbps" : "%"}</small></div></div><strong>${labels[m]}</strong><small id="detail-${m}" class="muted">Measuring…</small></div>`).join("")}</div>
  <div class="performance-meta"><span id="cpu-temp">CPU temperature: —</span><span id="gpu-temp">GPU temperature: —</span><span id="drive-temp">Drive temperature: —</span><span id="vram">Dedicated VRAM used: —</span></div><details class="temp-details"><summary>Temperature sensors</summary><div id="sensor-details" class="muted">Reading sensors…</div></details></section>
  <section class="card stack"><div class="spread"><h2>Storage capacity</h2><span class="muted" id="net-state"></span></div><div id="storage-capacity">Reading storage…</div><div class="network-detail"><span id="network-rate">Network activity: —</span><span id="connection-type">Link: —</span></div></section>
  <section class="card stack history-card"><div class="spread"><h2>Performance history</h2><select id="history-range" aria-label="History range"><option value="60">Last minute</option><option value="300" selected>Last 5 minutes</option><option value="900">Last 15 minutes</option></select></div><div class="history-tabs">${historyMetrics.map((m, i) => `<button data-metric="${m}" class="${i === 0 ? "active" : ""}">${labels[m]}</button>`).join("")}</div><div class="chart-wrap"><canvas id="history-chart" aria-label="Performance history chart"></canvas><div id="chart-tooltip" class="chart-tooltip" hidden></div></div><small id="history-label" class="muted">Measurements are local to this session.</small></section>
  <section class="card stack"><div class="spread"><h2>Hardware health</h2><button id="drive-check" title="Read-only storage diagnostics; Windows may request administrator approval">Check drive health (admin)</button></div><div class="health-grid"><div><h3>Battery</h3><div id="battery-health" class="muted">Checking…</div></div><div><h3>Drive health</h3><div id="ssd-health" class="muted">Checking…</div><div id="admin-health" class="muted"></div></div></div></section>
  <section class="card stack"><div class="spread"><h2>Health suggestions</h2><span class="muted">Recommendations only</span></div><div id="suggestions" class="stack">Waiting for readings.</div></section></div>`;
    const get = (id: string) => host.querySelector<HTMLElement>("#" + id)!;
    const htmlCache = new Map<string, string>();
    function html(id: string, markup: string) { if (htmlCache.get(id) !== markup) { get(id).innerHTML = markup; htmlCache.set(id, markup) } }
    let metric: Metric = "cpu", range = 300, lastGraph = 0, hover = -1, lastHardware: unknown = null;
    const canvas = get("history-chart") as HTMLCanvasElement;
    const tooltip = get("chart-tooltip");
    function drawChart(force = false) {
      if (!force && Date.now() - lastGraph < 950) return; lastGraph = Date.now();
      const w = canvas.clientWidth, h = canvas.clientHeight; if (!w || !h) return;
      const dpi = Math.min(devicePixelRatio || 1, 2); if (canvas.width !== Math.round(w * dpi) || canvas.height !== Math.round(h * dpi)) { canvas.width = Math.round(w * dpi); canvas.height = Math.round(h * dpi) }
      const ctx = canvas.getContext("2d"); if (!ctx) return; ctx.setTransform(dpi, 0, 0, dpi, 0, 0); ctx.clearRect(0, 0, w, h);
      const now = Date.now(), start = now - range * 1000, points = monitor.history.filter(p => p.time >= start);
      const vmax = metric === "network" ? Math.max(1, ...points.map(p => p.network ?? 0)) * 1.08 : metric.endsWith("Temp") ? Math.max(100, Math.ceil(Math.max(0, ...points.map(p => p[metric] ?? 0)) / 20) * 20) : 100;
      const pad = { l: 42, r: 10, t: 12, b: 26 }, cw = Math.max(1, w - pad.l - pad.r), ch = Math.max(1, h - pad.t - pad.b);
      const x = (t: number) => pad.l + (t - start) / (now - start) * cw, y = (n: number) => pad.t + ch * (1 - n / vmax);
      const css = getComputedStyle(document.documentElement), muted = css.getPropertyValue("--muted").trim() || "#718096";
      ctx.font = "11px system-ui"; ctx.fillStyle = muted; ctx.strokeStyle = "rgba(130,145,167,.2)"; ctx.lineWidth = 1;
      for (let i = 0; i <= 4; i++) { const n = vmax * i / 4, py = y(n); ctx.beginPath(); ctx.moveTo(pad.l, py); ctx.lineTo(w - pad.r, py); ctx.stroke(); ctx.fillText(metric === "network" ? n.toFixed(n < 10 ? 1 : 0) : n.toFixed(0) + metricUnit(metric), 2, py + 4) }
      for (let i = 0; i <= 3; i++) { const t = start + range * 1000 * i / 3; ctx.fillText(i === 3 ? "Now" : Math.round((now - t) / 1000) + "s", Math.min(w - 36, x(t)), h - 7) }
      ctx.strokeStyle = colors[metric]; ctx.lineWidth = 2; ctx.lineJoin = "round"; ctx.beginPath();
      let prev: number | null = null; let lastY: number | null = null;
      for (const p of points) { const n = p[metric]; if (n === null || !Number.isFinite(n)) { prev = null; continue } const xx = x(p.time), yy = y(n); if (prev === null || p.time - prev > 4000) ctx.moveTo(xx, yy); else ctx.lineTo(xx, yy); prev = p.time; lastY = yy } ctx.stroke();
      if (prev !== null && lastY !== null && points.length === 1) { ctx.fillStyle = colors[metric]; ctx.beginPath(); ctx.arc(x(prev), lastY, 3, 0, Math.PI * 2); ctx.fill() }
      if (hover >= pad.l && points.length) { const t = start + (hover - pad.l) / cw * (now - start); const p = points.reduce((a, b) => Math.abs(a.time - t) < Math.abs(b.time - t) ? a : b); ctx.strokeStyle = "rgba(130,145,167,.7)"; ctx.beginPath(); ctx.moveTo(x(p.time), pad.t); ctx.lineTo(x(p.time), h - pad.b); ctx.stroke(); tooltip.hidden = false; tooltip.style.left = Math.min(w - 125, Math.max(0, x(p.time))) + "px"; tooltip.textContent = new Date(p.time).toLocaleTimeString() + " · " + val(p[metric], metricUnit(metric)) } else tooltip.hidden = true;
      updateText(get("history-label"), points.length ? points.length + " samples · " + labels[metric] + (metric === "network" ? " (aggregate Mbps)" : " (" + metricUnit(metric).trim() + ")") + " · Session only" : "Waiting for data");
    }
    canvas.onpointermove = e => { hover = e.offsetX; drawChart(true) }; canvas.onpointerleave = () => { hover = -1; drawChart(true) }; const ro = new ResizeObserver(() => drawChart(true)); ro.observe(canvas);
    get("history-range").onchange = () => { range = Number((get("history-range") as HTMLSelectElement).value); drawChart(true) };
    for (const b of host.querySelectorAll<HTMLButtonElement>("[data-metric]")) b.onclick = () => { metric = b.dataset.metric as Metric; for (const tab of host.querySelectorAll("[data-metric]")) tab.classList.toggle("active", tab === b); drawChart(true) };
    get("advanced").onclick = () => { const p = get("advanced-panel"); p.hidden = !p.hidden; get("advanced").setAttribute("aria-expanded", String(!p.hidden)) };
    get("overlay").onclick = () => void toggleOverlay(!monitor.overlay);
    get("drive-check").onclick = () => void checkDriveHealth();
    function draw() {
      const p = metricValues(), f = monitor.fast, io = monitor.io, e = monitor.extra, hw = monitor.hardware;
      updateText(get("os"), io?.os || "Windows");
      updateText(get("uptime"), monitor.net ? "Uptime: " + uptime(monitor.net.uptime) : "Uptime: —");
      updateText(get("monitor-status"), f?.cpu_status === "live" ? "Live" : "Sampling…");
      updateText(get("overlay"), monitor.overlay ? "Hide overlay" : "Performance overlay");
      let link = hw?.adapters?.length === 1 ? hw.adapters[0] : null;
      const speed = link ? Math.max(link.rx_speed || 0, link.tx_speed || 0) : 0;
      for (const m of metrics) {
        const n = p[m], ring = get("ring-" + m); let percent = n;
        // Network is a rate, not percentage unless a single usable reported link speed exists.
        // The sysinfo rate is aggregate (including virtual adapters), so avoid misleading utilization.
        if (m === "network") percent = networkUtilization();
        ring.style.setProperty("--amount", percent === null ? "0%" : pct(percent) + "%");
        ring.classList.toggle("gauge-unavailable", percent === null);
        updateText(get("value-" + m), n === null ? "—" : m === "network" ? (percent === null ? n.toFixed(n < 10 ? 1 : 0) : Math.round(percent) + "%") : Math.round(n).toString() + "%");
        updateText(get("unit-" + m), m === "network" ? (percent === null ? "Mbps" : "of link") : n === null ? "Unavailable" : "");
        ring.setAttribute("aria-label", labels[m] + " " + val(n, m === "network" ? " Mbps" : " percent"));
      }
      updateText(get("detail-cpu"), hw?.cpu?.[0] || "Processor");
      updateText(get("detail-ram"), f?.memory ? bytes(f.memory.used) + " / " + bytes(f.memory.total) : "Physical RAM");
      updateText(get("detail-gpu"), hw?.gpu?.[0] || "Graphics");
      updateText(get("detail-disk"), "Physical disk busy time");
      updateText(get("detail-network"), io?.io_fresh ? "↓ " + bytes(io.rx) + "/s · ↑ " + bytes(io.tx) + "/s" : "Aggregate traffic");
      const cpuSensor = temperatureSensor("cpu"), gpuSensor = temperatureSensor("gpu");
      updateText(get("cpu-temp"), "CPU temperature: " + (cpuSensor ? val(cpuSensor.value, "°C") : "No CPU sensor reported"));
      updateText(get("gpu-temp"), "GPU temperature: " + (gpuSensor ? val(gpuSensor.value, "°C") : "No GPU sensor reported"));
      updateText(get("drive-temp"), "Drive temperature: " + (driveTemperature() === null ? "Not reported" : val(driveTemperature(), "°C")));
      get("cpu-temp").title = cpuSensor ? cpuSensor.source + " · " + cpuSensor.name : "CPU die temperature requires a supported sensor provider (e.g. existing LibreHardwareMonitor WMI)";
      get("gpu-temp").title = gpuSensor ? gpuSensor.source + " · " + gpuSensor.name : "No supported GPU sensor available";
      const sensors = Date.now() - monitor.sensorAt < 30_000 ? monitor.sensors.filter(s => validTemp(s.value)) : [];
      html("sensor-details", sensors.length ? sensors.map(s => `<div class="sensor-row"><span><strong>${esc(sensorKind(s) === "zone" ? "System thermal zone" : s.name)}</strong><small>${esc(s.source)}${sensorKind(s) === "zone" ? " · not CPU die" : ""}</small></span><strong>${val(s.value, "°C")}</strong></div>`).join("") : `<p>${esc(monitor.sensorError || "No temperature sensors were exposed by Windows or installed hardware monitors.")}</p>`);

      updateText(get("vram"), "Dedicated VRAM used: " + (e?.vram == null ? "—" : bytes(e.vram)));
      updateText(get("net-state"), networkLabel()); get("net-state").classList.toggle("offline-text", monitor.offline);
      updateText(get("network-rate"), io?.io_fresh ? "Download " + bytes(io.rx) + "/s · Upload " + bytes(io.tx) + "/s" : "Network activity: —");
      const radio = hw?.radio ? ({ "802.11be": "Wi-Fi 7", "802.11ax": "Wi-Fi 6 / 6E", "802.11ac": "Wi-Fi 5", "802.11n": "Wi-Fi 4" } as Record<string, string>)[hw.radio] || hw.radio : null;
      updateText(get("connection-type"), radio ? radio + " · " + (link?.speed || "link speed unavailable") : link ? link.name + " · " + (link.speed || speed / 1e6 + " Mbps") : hw?.adapters?.map(a => a.name + " " + a.speed).join(" · ") || "Connection type unavailable");
      html("storage-capacity", io?.disks?.length ? io.disks.map(d => `<div class="drive-capacity"><div class="spread"><strong>${esc(d.name)}</strong><small>${bytes(d.total - d.free)} used / ${bytes(d.total)}</small></div>${bar(d.total ? 100 * (d.total - d.free) / d.total : 0)}<small class="muted">${bytes(d.free)} available</small></div>`).join("") : "<p class='muted'>Storage data unavailable</p>");
      if (hw !== lastHardware || lastHardware === null) {
        lastHardware = hw;
        const rows = hw ? [
          ["GPU", hw.gpu?.join(" · ") || "Not reported"], ["CPU", hw.cpu?.join(" · ") || "Not reported"],
          ["RAM", hw.ram?.length ? hw.ram.map(r => bytes(r.capacity) + " " + (ramType[r.type] || "Type unknown") + " · " + (r.speed || r.rated || "—") + " MT/s").join(" / ") : "Not reported"],
          ["SSD / storage", hw.disks?.map(d => d.name + " · " + d.media + " · " + bytes(d.size)).join(" / ") || "Not reported"],
          ["BIOS version", hw.bios?.join(" · ") || "Not reported"], ["Firmware mode", hw.firmware || "Unknown"]
        ] : []; html("advanced-info", rows.length ? rows.map(([k, v]) => `<div><small class="muted">${esc(k)}</small><strong>${esc(v)}</strong></div>`).join("") + (hw?.firmware === "Legacy BIOS" ? '<div class="firmware-note">Legacy BIOS detected. Official Windows 11 requirements already specify UEFI and Secure Boot capability; check compatibility before making firmware changes.</div>' : "") : "<p class='muted'>" + esc(monitor.hardwareError || "Reading advanced hardware…") + "</p>");
        html("battery-health", hw?.battery?.length || hw?.capacities?.length ? `${(hw.battery || []).map(b => `<p><strong>${esc(b.name || "Battery")}</strong> · ${Number.isFinite(b.charge) ? b.charge + "%" : "—"} · ${({ 1: "Discharging", 2: "AC power", 3: "Fully charged", 4: "Low", 5: "Critical", 6: "Charging", 7: "Charging", 8: "Charging", 9: "Charging", 11: "Partially charged" } as Record<number, string>)[b.status] || "Unknown status"}</p>`).join("")}${(hw.capacities || []).map(b => `<small>Design ${b.design} mWh · Full ${b.full ?? "—"} mWh · ${b.charging === true ? "Charging" : b.online === true ? "On AC power" : b.online === false ? "On battery" : "Power status unavailable"} · Wear ${b.full && b.design ? Math.max(0, 100 - b.full / b.design * 100).toFixed(1) + "%" : "Unavailable"}</small>`).join("<br>")}` : "No battery data reported.");

      }
      const drives = driveRows();
      function diskMarkup(d: DiskReading) {
        const status = driveStatus(d), parts: string[] = [];
        if (d.bus && d.bus !== "Unknown") parts.push(d.bus);
        if (d.media && d.media !== "Unspecified") parts.push(d.media);
        if (d.temperature != null && validTemp(d.temperature)) parts.push(val(d.temperature, "°C") + " · " + (d.temperature_source || "Windows reliability"));
        if (d.wear != null && Number.isFinite(d.wear) && d.wear >= 0) parts.push("Endurance used " + (d.wear === 255 ? "≥255" : d.wear) + "%");
        if (d.spare != null) parts.push("Available spare " + d.spare + "%");
        if (d.power_on_hours != null) parts.push(d.power_on_hours + " power-on h");
        if (d.media_errors != null) parts.push("Media errors " + d.media_errors);
        if (d.read_errors != null || d.write_errors != null) parts.push("Uncorrected read/write errors " + (d.read_errors ?? "not reported") + "/" + (d.write_errors ?? "not reported"));
        return `<div class="drive-health"><strong>${esc(d.name || ("Disk " + d.index))}</strong><span class="${status.warning ? "health-warning" : "health-source"}">${esc(status.label)}</span><small>${esc(status.source)}</small><small>${parts.length ? esc(parts.join(" · ")) : "Temperature/endurance not reported"}</small>${d.identity_mismatch ? '<small>Drive identity changed during scan; showing direct reading only.</small>' : ""}</div>`;
      }
      html("ssd-health", drives.length ? drives.map(diskMarkup).join("") : `<p>${esc(monitor.driveError || (monitor.driveAt ? "No storage health records were exposed. Try the administrator check." : "Reading Windows storage and SMART status…"))}</p>`);
      const manual = Date.now() - monitor.adminDriveAt < 5 * 60 * 1000 ? mergeDriveRows(monitor.adminDrive) : [];
      html("admin-health", manual.length ? `<details open><summary>Last administrator check · ${new Date(monitor.adminDriveAt).toLocaleTimeString()} (snapshot)</summary>${manual.map(diskMarkup).join("")}</details>` : "");
      const check = get("drive-check") as HTMLButtonElement; check.disabled = monitor.driveBusy || monitor.driveQuerying; updateText(check, monitor.driveBusy ? "Checking drive health…" : monitor.driveQuerying ? "Reading drive health…" : "Check drive health (admin)");
      const suggestions: { text: string; where: string; label: string }[] = [];
      if (p.cpu !== null && p.cpu >= 85) suggestions.push({ text: "CPU load is high. Review running processes if it persists.", where: "process", label: "Review processes" });
      if (p.ram !== null && p.ram >= 85) suggestions.push({ text: "Memory usage is high. Review running apps before closing anything.", where: "process", label: "Review processes" });
      for (const d of io?.disks || []) if (d.total && d.free / d.total < .1) suggestions.push({ text: d.name + " has less than 10% free space.", where: "cleanup", label: "Review cleanup" });
      for (const d of drives) if (driveStatus(d).warning) suggestions.push({ text: d.name + " reports " + driveStatus(d).label + ". Back up data; review the drive diagnostics.", where: "repair", label: "Review diagnostics" });
      for (const ev of hw?.health_events || []) suggestions.push({ text: ev.provider + " reported " + ev.count + " event(s), ID " + ev.id + ". " + (ev.id === 55 || ev.id === 98 ? "Back up files and consider chkdsk /scan." : ev.id === 20 ? "Check Windows Update errors; consider DISM /CheckHealth." : "Review drive diagnostics and consider a read-only disk check."), where: "repair", label: "Review diagnostics" });
      if (monitor.net?.connectivity === "limited" || monitor.offline) suggestions.push({ text: "Network access may be unavailable. Review connection settings; ipconfig /all can help diagnose configuration.", where: "repair", label: "Review networking" });
      html("suggestions", suggestions.length ? suggestions.map(s => `<div class="notice spread"><span>${esc(s.text)}</span><button data-target="${s.where}" ${monitor.offline ? "disabled" : ""}>${s.label}</button></div>`).join("") : "<p class='muted'>No resource warnings from available current readings. This is not a full corruption or malware scan. Run read-only SFC /verifyonly or DISM /CheckHealth if Windows behaves unusually.</p>");
      for (const b of get("suggestions").querySelectorAll<HTMLButtonElement>("[data-target]")) b.onclick = () => commandLink(b.dataset.target!);
      drawChart();
    }
    const unsub = subscribeMonitor(draw);
    return () => { unsub(); ro.disconnect() };
  }
};