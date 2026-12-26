import logoUrl from "./assets/fixable-badge.png";
export { logoUrl };
declare global { interface Window { __TAURI__?: { core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> }, event: { listen(name: string, handler: () => void): Promise<() => void> }, window: { getCurrentWindow(): { isMinimized(): Promise<boolean> } } } } }
export const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!window.__TAURI__) throw new Error("Open Fixable through cargo run; system data is only available in the desktop app.");
  return window.__TAURI__.core.invoke<T>(cmd, args);
}
export const esc = (x: unknown) => String(x ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] ?? c));
export function bytes(n: number) { if (!Number.isFinite(n) || n < 0) return "—"; const u = ["B", "KB", "MB", "GB", "TB"]; let i = 0; while (n >= 1024 && i < u.length - 1) { n /= 1024; i++ } return n.toFixed(i === 0 ? 0 : 1) + " " + u[i] }
export const pct = (n: number) => Math.max(0, Math.min(100, Number.isFinite(n) ? n : 0));
export const bar = (n: number) => `<div class="bar" role="progressbar" aria-label="Resource utilization" aria-valuenow="${Math.round(pct(n))}" aria-valuemin="0" aria-valuemax="100"><i style="width:${pct(n)}%"></i></div>`;
export const error = (e: unknown) => e instanceof Error ? e.message : String(e);
let toastTimer = 0;
export function toast(message: string) { $("toast").textContent = message; $("toast").classList.add("visible"); clearTimeout(toastTimer); toastTimer = window.setTimeout(() => $("toast").classList.remove("visible"), 6500) }
export async function confirmAction(title: string, message: string): Promise<boolean> { const d = $<HTMLDialogElement>("confirm"); $("confirm-title").textContent = title; $("confirm-text").textContent = message; return new Promise(resolve => { d.returnValue = "cancel"; d.addEventListener("close", () => resolve(d.returnValue === "yes"), { once: true }); d.showModal() }) }
export function record(action: string, detail: string) { try { const log: LogEntry[] = JSON.parse(localStorage.getItem("fixable-log") || "[]"); log.unshift({ time: new Date().toISOString(), action, detail }); localStorage.setItem("fixable-log", JSON.stringify(log.slice(0, 250))) } catch {/* storage unavailable */ } }
export interface LogEntry { time: string; action: string; detail: string }
export type Page = { title: string; description: string; icon: string; render: (host: HTMLElement) => void | (() => void) };