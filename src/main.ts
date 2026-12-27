import "./styles.css";
import { $, Page, esc, toast } from "./ui";
import { dashboard } from "./dashboard";
import { cleanupPage, storagePage } from "./storage";
import { startupPage, processPage, appsPage } from "./manage";
import { toolsPage } from "./tools";
import { settingsPage, updatesPage, applyTheme } from "./settings";
import { startUpdateChecks, subscribeUpdates, updateSnapshot } from "./update-client";
const pages: Page[] = [dashboard, cleanupPage, storagePage, startupPage, processPage, appsPage, toolsPage, updatesPage, settingsPage];
let dispose: void | (() => void);
function select(page: Page) { dispose?.(); $("header").innerHTML = `<div><h1>${esc(page.title)}</h1><p>${esc(page.description)}</p></div>`; for (const b of $("nav").querySelectorAll("button")) { const current = b.dataset.page === page.title; b.classList.toggle("current", current); if (current) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current") } dispose = page.render($("content")); }
for (const p of pages) { const b = document.createElement("button"); b.dataset.page = p.title; b.innerHTML = `<span class="nav-icon" aria-hidden="true">${esc(p.icon)}</span><span>${esc(p.title)}</span>`; b.onclick = () => select(p); $("nav").append(b) }
applyTheme();
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);
select(dashboard);
subscribeUpdates(() => { const state = updateSnapshot(); $("app-version").textContent = state.current ? "v" + state.current + (state.development ? " · Dev" : "") : "Version unavailable"; const b = $("nav").querySelector<HTMLButtonElement>('[data-page="Software updates"]'); if (b) { let dot = b.querySelector(".update-dot"); if (state.result?.available && !dot) { dot = document.createElement("span"); dot.className = "update-dot"; dot.setAttribute("aria-label", "Update available"); b.append(dot) } else if (!state.result?.available && dot) { dot.remove() } } });
startUpdateChecks();

void window.__TAURI__?.event.listen("repair-close-blocked", () => toast("A Windows repair command is running. Wait for it to finish before closing Fixable.")).catch(() => { });
void window.__TAURI__?.event.listen("update-close-blocked", () => toast("Fixable is downloading or installing an update. Wait for it to finish.")).catch(() => { });