import { invoke, toast, record, bytes } from "./ui";
import { DriveScan, Sensor, hottest, mergeDriveRows, driveStatus, validTemp } from "./health-policy";
import { ConnectivityTracker, linkUtilization, appendHistory, sustained } from "./monitor-policy";
export interface Drive { name: string; total: number; free: number; read_rate: number; write_rate: number }
export interface Fast { cpu: number | null; cpu_status: string; memory: { used: number; total: number } | null }
export interface IO { rx: number; tx: number; disks: Drive[]; os: string; io_fresh: boolean; interfaces?: { name: string; rx: number; tx: number }[] }
export interface Extra { gpu: number | null; vram: number | null; disk: number | null }
export interface Hardware {
  cpu: string[]; gpu: string[]; ram: { capacity: number; type: number; speed: number; rated: number }[]; bios: string[]; firmware: string;
  disks: { name: string; size: number; media: string }[];
  battery: { name: string; charge: number; status: number }[]; capacities: { design: number; full: number | null; charging: boolean | null; online: boolean | null }[];
  health_events?: { provider: string; id: number; count: number }[];
  adapters: { name: string; description: string; speed: string; rx_speed: number; tx_speed: number }[]; radio: string | null;
}
export type ResourceMetric = "cpu" | "ram" | "gpu" | "disk" | "network";
export type Metric = ResourceMetric | "cpuTemp" | "gpuTemp" | "driveTemp";
export type Point = { time: number; cpu: number | null; ram: number | null; gpu: number | null; disk: number | null; network: number | null; cpuTemp: number | null; gpuTemp: number | null; driveTemp: number | null };
export type Notice = { id: string; title: string; description: string; action?: string; at: number };
type Net = { connectivity: string; uptime: number };
export const monitor = { fast: null as Fast | null, io: null as IO | null, extra: null as Extra | null, hardware: null as Hardware | null, net: null as Net | null, offline: false, history: [] as Point[], notices: [] as Notice[], hardwareError: "", overlay: false, sensors: [] as Sensor[], sensorAt: 0, sensorError: "", drives: null as DriveScan | null, driveAt: 0, driveError: "", adminDrive: null as DriveScan | null, adminDriveAt: 0, driveBusy: false, driveQuerying: false };
const listeners = new Set<() => void>(); let started = false, lastHistory = 0; let connectivity = new ConnectivityTracker();
const highSince = new Map<string, number>(), notified = new Map<string, number>();
export const subscribeMonitor = (fn: () => void) => { listeners.add(fn); fn(); return () => { listeners.delete(fn) } };
function publish() { for (const f of listeners) f() }
export const notificationsEnabled = () => { try { return localStorage.getItem("fixable-notifications") !== "off" } catch { return true } };
export function setNotifications(on: boolean) { try { localStorage.setItem("fixable-notifications", on ? "on" : "off") } catch { }; publish() }
export function clearNotices() { monitor.notices = []; publish() }
function notify(id: string, title: string, description: string, action?: string) {
  if (!notificationsEnabled()) return;
  const now = Date.now(); if ((notified.get(id) || 0) + 10 * 60 * 1000 > now) return;
  notified.set(id, now);
  monitor.notices.unshift({ id, title, description, action, at: now }); monitor.notices.splice(0, 40);
  toast(title + " — " + description); record("Health alert", title);
}
export function metricValues(): Omit<Point, "time"> {
  const f = monitor.fast, io = monitor.io, e = monitor.extra;
  return { cpu: f?.cpu ?? null, ram: f?.memory && f.memory.total > 0 ? f.memory.used / f.memory.total * 100 : null, gpu: e?.gpu ?? null, disk: e?.disk ?? null, network: io?.io_fresh ? (io.rx + io.tx) * 8 / 1e6 : null, cpuTemp: temperature("cpu"), gpuTemp: temperature("gpu"), driveTemp: driveTemperature() };
}
function recordHistory() {
  const now = Date.now(); if (now - lastHistory < 950) return;
  if (now - lastHistory > 5000) highSince.clear();
  lastHistory = now; const p = { time: now, ...metricValues() };
  appendHistory(monitor.history, p);
  const tests: [ResourceMetric, number, string, string][] = [
    ["cpu", 90, "Sustained CPU load", "Review running processes; high usage alone does not indicate corruption."],
    ["ram", 90, "Memory is nearly full", "Review resource-intensive processes and save your work."],
    ["gpu", 95, "Sustained GPU load", "Check graphics-intensive apps if you experience stuttering."],
    ["disk", 95, "Disk is busy", "Review storage activity; if accompanied by errors, consider a read-only disk check."]];
  for (const [id, threshold, title, desc] of tests) {
    if (sustained(highSince, id, p[id], threshold, now)) notify(id, title, desc, id === "disk" ? "repair" : "process");
  }
  for (const d of monitor.io?.disks ?? []) if (d.total > 0 && d.free / d.total < .1) notify("space-" + d.name, "Low storage space", d.name + " has " + bytes(d.free) + " free. Review cleanup.", "cleanup");
  for (const ev of monitor.hardware?.health_events ?? []) notify("event-" + ev.provider + "-" + ev.id, "Windows reported a recent warning", ev.provider + " · Event " + ev.id + ". Review diagnostics; this does not prove corruption.", "repair");
  for (const d of driveRows()) if (driveStatus(d).warning) notify("health-" + d.index, "Drive health warning", d.name + " reports " + driveStatus(d).label + ". Back up important files; review drive diagnostics.", "repair");
}
function schedule<T>(ms: number, read: () => Promise<T>, apply: (v: T) => void, fail?: (e: unknown) => void) {
  let last = 0, timer = 0, busy = false;
  const run = async () => {
    if (busy) return;
    if (document.hidden && !monitor.overlay) { timer = window.setTimeout(run, 3000); return }
    busy = true; last = performance.now();
    try { if (!monitor.overlay && await window.__TAURI__?.window.getCurrentWindow().isMinimized()) return; apply(await read()); publish() }
    catch (e) { fail?.(e); publish() }
    finally { busy = false; timer = window.setTimeout(run, Math.max(150, ms - (performance.now() - last))) }
  };
  timer = window.setTimeout(run, 0);
  return () => clearTimeout(timer);
}
export async function toggleOverlay(enabled: boolean) { try { monitor.overlay = await invoke<boolean>("set_overlay", { enabled }); publish() } catch (e) { toast(String(e)) } }
export function startMonitoring() {
  if (started || !window.__TAURI__) return; started = true;
  void window.__TAURI__.event.listen("performance-overlay-closed", () => { monitor.overlay = false; publish() }).catch(() => { });
  schedule(500, () => invoke<Fast | null>("dashboard", { reset: false }), v => { monitor.fast = v; recordHistory() }, () => { monitor.fast = null });
  schedule(1200, () => invoke<IO | null>("dashboard_io"), v => { monitor.io = v }, () => { monitor.io = null });
  schedule(2000, () => invoke<Extra>("performance_extra"), v => { monitor.extra = v }, () => { monitor.extra = null });
  schedule(3000, () => invoke<Net>("network_state"), v => {
    monitor.net = v;
    monitor.offline = connectivity.update(v.connectivity, Date.now());
  }, () => { monitor.net = null; connectivity = new ConnectivityTracker(); monitor.offline = false });
  schedule(50_000, () => invoke<Hardware>("hardware_overview"), v => { monitor.hardware = v; monitor.hardwareError = "" }, () => { monitor.hardwareError = "Some hardware info could not be read; retrying automatically."; monitor.hardware = null });
  schedule(10_000, () => invoke<{ sensors: Sensor[] }>("hardware_temperatures"), v => { monitor.sensors = Array.isArray(v.sensors) ? v.sensors : []; monitor.sensorAt = Date.now(); monitor.sensorError = "" }, () => { monitor.sensors = []; monitor.sensorAt = 0; monitor.sensorError = "Temperature sensor query failed; retrying." });
  schedule(45_000, async () => { if (monitor.driveBusy) return null; monitor.driveQuerying = true; publish(); try { return await invoke<DriveScan>("hardware_drives") } finally { monitor.driveQuerying = false } }, v => { if (v) { monitor.drives = v; monitor.driveAt = Date.now(); monitor.driveError = "" } }, () => { if (!monitor.driveBusy) { monitor.driveError = "Storage query failed; retrying automatically."; monitor.drives = null; monitor.driveAt = 0 } });

}
export const networkLabel = () => monitor.offline ? "No internet connection" : monitor.net?.connectivity === "online" ? "Internet connected" : monitor.net?.connectivity === "offline" ? "Verifying connection…" : monitor.net?.connectivity === "local" || monitor.net?.connectivity === "limited" ? "Limited or local connection" : "Connection status unavailable";
export function uptime(seconds: number) { return (seconds >= 86400 ? Math.floor(seconds / 86400) + "d " : "") + Math.floor(seconds % 86400 / 3600) + "h " + Math.floor(seconds % 3600 / 60) + "m" }
export function temperatureSensor(which: "cpu" | "gpu") { return Date.now() - monitor.sensorAt < 30_000 ? hottest(monitor.sensors, which) : null }
export function temperature(which: "cpu" | "gpu"): number | null { return temperatureSensor(which)?.value ?? null }
export function driveRows() { return mergeDriveRows(Date.now() - monitor.driveAt < 90_000 ? monitor.drives : null) }
export function driveTemperature(): number | null {
  const values = driveRows().map(d => d.temperature).filter(validTemp);
  return values.length ? Math.max(...values) : null;
}
export async function checkDriveHealth() {
  if (monitor.driveBusy || monitor.driveQuerying) return;
  monitor.driveBusy = true; publish();
  try { monitor.adminDrive = await invoke<DriveScan>("hardware_drives_admin"); monitor.adminDriveAt = Date.now(); toast("Administrator drive check complete"); for (const d of mergeDriveRows(monitor.adminDrive)) if (driveStatus(d).warning) notify("health-" + d.index, "Drive health warning", d.name + " reports " + driveStatus(d).label + ". Back up important files.", "repair") }
  catch (e) { toast(String(e)) }
  finally { monitor.driveBusy = false; publish() }
}
// Match interface names exactly before computing network utilization. Unknown,
// virtual, and unmatched traffic is shown as a rate rather than a fake percent.
export function networkUtilization(): number | null {
  const io = monitor.io, hw = monitor.hardware;
  return io?.io_fresh ? linkUtilization(io.interfaces ?? [], hw?.adapters ?? []) : null;
}