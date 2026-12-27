import "./styles.css";
import { $, Page, esc, toast, invoke } from "./ui";
import { dashboard } from "./dashboard";
import { cleanupPage, storagePage } from "./storage";
import { startupPage, processPage, appsPage } from "./manage";
import { toolsPage } from "./tools";
import { settingsPage, updatesPage, applyTheme } from "./settings";
import { startUpdateChecks, subscribeUpdates, updateSnapshot } from "./update-client";
import { monitor, subscribeMonitor, startMonitoring, clearNotices, networkLabel, notificationsEnabled } from "./monitor";
import { startOverlay } from "./overlay";
declare global { interface Window { __FIXABLE_OVERLAY__?: boolean } }
function combined(title: string, description: string, icon: string, tabs: { name: string; page: Page }[]): Page {
    let first = 0;
    return {
        title, description, icon, render(host) {
            host.innerHTML = '<div class="section-tabs" role="tablist">' + tabs.map((t, i) => '<button role="tab" data-tab="' + i + '">' + esc(t.name) + '</button>').join("") + '</div><div class="combined-body"></div>';
            const body = host.querySelector<HTMLElement>(".combined-body")!;
            let cleanup: void | (() => void);
            function pick(index: number) { cleanup?.(); first = index; for (const b of host.querySelectorAll<HTMLButtonElement>("[data-tab]")) { const on = Number(b.dataset.tab) === index; b.classList.toggle("active", on); b.setAttribute("aria-selected", String(on)) } cleanup = tabs[index].page.render(body) }
            for (const b of host.querySelectorAll<HTMLButtonElement>("[data-tab]")) b.onclick = () => pick(Number(b.dataset.tab));
            pick(first);
            const event = (e: Event) => { const detail = (e as CustomEvent).detail; if (title.startsWith("System") && (detail === "cleanup" || detail === "repair")) pick(detail === "cleanup" ? 1 : 0); if (title.startsWith("Processes") && detail === "process") pick(0) };
            window.addEventListener("fixable-tab", event);
            return () => { cleanup?.(); window.removeEventListener("fixable-tab", event) };
        }
    };
}
function start() {
    const processes = combined("Processes & Startup apps", "Review active processes and sign-in programs", "≋", [{ name: "Processes", page: processPage }, { name: "Startup apps", page: startupPage }]);
    const repair = combined("System repair & Cleanup", "Inspect Windows health and recover storage space", "✚", [{ name: "System repair", page: toolsPage }, { name: "Cleanup", page: cleanupPage }]);
    const pages: Page[] = [dashboard, storagePage, processes, appsPage, repair, updatesPage, settingsPage];
    let dispose: void | (() => void), current = dashboard;
    function select(page: Page) {
        if (monitor.offline && page !== dashboard) { toast("No internet connection. Dashboard remains available."); return }
        dispose?.(); current = page;
        $("header").innerHTML = '<div><h1>' + esc(page.title) + '</h1><p>' + esc(page.description) + '</p></div><div class="header-actions"><button id="website" title="Open official website">Website ↗</button><button id="notifications" title="Notifications" aria-label="Notifications">Notifications</button></div>';
        $("website").onclick = () => void invoke("open_website").catch(e => toast(String(e)));
        $("notifications").onclick = () => { const panel = $("notification-panel"); panel.hidden = !panel.hidden; drawNotifications() };
        for (const b of $("nav").querySelectorAll("button")) { const on = b.dataset.page === page.title; b.classList.toggle("current", on); if (on) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current") }
        dispose = page.render($("content")); drawNotifications();
    }
    function drawNotifications() {
        const b = $("notifications"); if (b) b.textContent = "Notifications" + (monitor.notices.length ? " (" + monitor.notices.length + ")" : "");
        const panel = $("notification-panel"); if (!panel || panel.hidden) return;
        panel.innerHTML = '<div class="spread"><h3>Notifications</h3><button id="clear-notices">Clear</button><button id="close-notices">Close</button></div>' + (!notificationsEnabled() ? '<p class="muted">Notifications are switched off in Settings.</p>' : "") + (monitor.notices.length ? monitor.notices.map(n => '<div class="notice-entry"><strong>' + esc(n.title) + '</strong><p>' + esc(n.description) + '</p><small>' + esc(new Date(n.at).toLocaleTimeString()) + '</small>' + (n.action ? '<button data-destination="' + esc(n.action) + '">Review</button>' : "") + '</div>').join("") : '<p class="muted">No notifications yet.</p>');
        $("clear-notices").onclick = clearNotices; $("close-notices").onclick = () => panel.hidden = true;
        for (const btn of panel.querySelectorAll<HTMLButtonElement>("[data-destination]")) btn.onclick = () => { panel.hidden = true; window.dispatchEvent(new CustomEvent("fixable-navigate", { detail: btn.dataset.destination })) };
    }
    for (const p of pages) { const b = document.createElement("button"); b.dataset.page = p.title; b.innerHTML = '<span class="nav-icon" aria-hidden="true">' + esc(p.icon) + '</span><span>' + esc(p.title) + '</span>'; b.onclick = () => select(p); $("nav").append(b) }
    const notices = document.createElement("section"); notices.id = "notification-panel"; notices.className = "notification-panel card"; notices.hidden = true; document.body.append(notices);
    applyTheme(); matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);
    select(dashboard); startMonitoring();
    subscribeMonitor(() => {
        for (const b of $("nav").querySelectorAll<HTMLButtonElement>("button")) { b.disabled = monitor.offline && b.dataset.page !== dashboard.title; b.title = b.disabled ? "No internet connection" : "" }
        if (monitor.offline && current !== dashboard) select(dashboard);
        $("connection-status").textContent = networkLabel(); drawNotifications();
    });
    window.addEventListener("fixable-navigate", (evt) => { const target = (evt as CustomEvent).detail; if (monitor.offline) { toast("No internet connection"); return } const p = target === "process" ? processes : repair; select(p); window.dispatchEvent(new CustomEvent("fixable-tab", { detail: target })) });
    subscribeUpdates(() => { const state = updateSnapshot(); $("app-version").textContent = state.current ? "v" + state.current + (state.development ? " · Dev" : "") : "Version unavailable"; const b = $("nav").querySelector<HTMLButtonElement>('[data-page="Software updates"]'); if (b) { let dot = b.querySelector(".update-dot"); if (state.result?.available && !dot) { dot = document.createElement("span"); dot.className = "update-dot"; dot.setAttribute("aria-label", "Update available"); b.append(dot) } else if (!state.result?.available && dot) dot.remove() } });
    startUpdateChecks();
    void window.__TAURI__?.event.listen("repair-close-blocked", () => toast("A Windows repair command is running. Wait for it to finish.")).catch(() => { });
    void window.__TAURI__?.event.listen("update-close-blocked", () => toast("Fixable is downloading or installing an update. Wait for it to finish.")).catch(() => { });
}
if (window.__FIXABLE_OVERLAY__) startOverlay(); else start();