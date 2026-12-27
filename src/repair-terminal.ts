// Render a read-only console transcript, not an interactive shell.
// Windows utilities often use CR and backspace to redraw the current line.
function renderConsole(raw: string): string {
    // Keep the ordinary log path inexpensive even for substantial reports.
    const text = raw.replace(/\r\n/g, "\n").replace(/\0/g, "");
    if (!/[\r\b\x1b]/.test(text)) return text;

    const lines: string[] = [];
    let line: string[] = [];
    let cursor = 0;
    for (let i = 0; i < text.length; i++) {
        const ch = text[i];
        if (ch === "\n") {
            lines.push(line.join(""));
            line = [];
            cursor = 0;
        } else if (ch === "\r") {
            cursor = 0;
        } else if (ch === "\b") {
            cursor = Math.max(0, cursor - 1);
        } else if (ch === "\x1b") {
            // Handle common ANSI line-erase sequences, ignore styling and other
            // escape sequences. Never let output become HTML or executable code.
            const csi = /^\x1b\[([0-?]*)([ -/]*)([@-~])/.exec(text.slice(i, i + 64));
            if (csi) {
                if (csi[3] === "K") {
                    if (csi[1] === "2") {
                        line = [];
                    } else if (csi[1] === "1") {
                        for (let j = 0; j <= cursor && j < line.length; j++) line[j] = " ";
                    } else {
                        line.length = Math.min(cursor, line.length);
                    }
                }
                i += csi[0].length - 1;
            } else if (text[i + 1] === "]") {
                // Ignore OSC commands (including terminal hyperlinks).
                const bell = text.indexOf("\x07", i + 2);
                const st = text.indexOf("\x1b\\", i + 2);
                if (bell >= 0 && (st < 0 || bell < st)) i = bell;
                else if (st >= 0) i = st + 1;
                else break;
            } else if (text[i + 1] === "[" && i + 1 < text.length) {
                break; // An incomplete sequence in a live snapshot.
            }
        } else if (ch >= " " || ch === "\t") {
            // Store Unicode code points together, including supplementary characters.
            const cp = String.fromCodePoint(text.codePointAt(i)!);
            if (cp.length === 2) i++;
            while (line.length < cursor) line.push(" ");
            line[cursor++] = cp;
        }
    }
    lines.push(line.join(""));
    return lines.join("\n");
}

type Progress = { key: string; percent: number; stage?: number; count?: number };
const PERCENT = "(\\d{1,3}(?:[.,]\\d+)?)";
const percentNumber = (value: string) => Number(value.replace(",", "."));
const validPercent = (value: number) => value >= 0 && value <= 100;
const DISM_BAR = new RegExp("^\\[[= >#-]*" + PERCENT + "\\s*%[= >#-]*\\]$");
const PLAIN_PROGRESS = new RegExp("^(verification\\s+|progress\\s*:?\\s*|)" + PERCENT +
    "\\s*(?:%|percent)\\s*(complete[d]?\\.?|)$", "i");
const isSfc = (id: string) => /^sfc_(?:scan|verify|file_scan|file_verify)$/.test(id);
const isDism = (id: string) => /^dism_(?:check|scan|restore|source|analyze|drivers)$/.test(id);
const isDisk = (id: string) => /^disk_(?:scan|check|repair)$/.test(id);

function progressLine(line: string, id: string): Progress | null {
    const text = line.trim();
    if (!isSfc(id) && !isDism(id) && !isDisk(id)) return null;
    // DISM's Windows console bar varies its spaces and '=' characters, but
    // all versions of the same bar have just one percentage.
    if (isDism(id)) {
        const bar = DISM_BAR.exec(text);
        if (bar && validPercent(percentNumber(bar[1]))) {
            return { key: "dism-bar", percent: percentNumber(bar[1]) };
        }
    }
    if (isDisk(id)) {
        // Modern CHKDSK includes counters, per-stage progress, total progress,
        // and a changing ETA. Reset the row when a new stage actually starts.
        const disk = /^Progress:\s*([\d,]+)\s+of\s+([\d,]+)\s+done;\s*Stage:\s*(\d{1,3}(?:[.,]\d+)?)\s*%;\s*Total:\s*(\d{1,3}(?:[.,]\d+)?)\s*%;\s*ETA:.*$/i.exec(text);
        if (disk && validPercent(percentNumber(disk[3])) && validPercent(percentNumber(disk[4]))) {
            return {
                key: "disk:" + disk[2], percent: percentNumber(disk[4]),
                stage: percentNumber(disk[3]), count: Number(disk[1].replace(/,/g, ""))
            };
        }
    }
    // Restrict plain percentage coalescing to progress-shaped output from
    // supported repair utilities. Never fold arbitrary diagnostics or logs.
    const known = PLAIN_PROGRESS.exec(text);
    if (known && validPercent(percentNumber(known[2]))) {
        return {
            key: "plain:" + known[1].replace(/[:\s]/g, "").toLowerCase(),
            percent: percentNumber(known[2])
        };
    }
    // SFC emits localized versions of 'Verification n% complete'. The
    // surrounding words must stay identical, with exactly one numerical
    // value, and only advancing consecutive rows can be coalesced.
    if (isSfc(id)) {
        const localized = /^([^\d%]+?)(\d{1,3}(?:[.,]\d+)?)\s*%([^\d%]*)$/u.exec(text);
        if (localized && validPercent(percentNumber(localized[2])) &&
            /(?:vérification|überprüfung|verificaci[oó]n|verificaç[aã]o|verifica|проверк|検証|验证|驗證|검증)/iu.test(localized[1] + localized[3]) &&
            /(?:termin|abgeschlossen|complet|conclu|заверш|完了|完成|완료)/iu.test(localized[1] + localized[3])) {
            return {
                key: "sfc:" + localized[1].trim() + "|" + localized[3].trim(),
                percent: percentNumber(localized[2])
            };
        }
    }
    return null;
}

function collapseProgress(text: string, id: string): string {
    if (!isSfc(id) && !isDism(id) && !isDisk(id)) return text;
    const rows: string[] = [];
    let previous: Progress | null = null;
    let previousIndex = -1;
    for (const line of text.split("\n")) {
        // Ordinary blank lines can occur between Windows' percentage ticks.
        // Preserve them except when two actual progress rows are merged.
        if (!line.trim()) { rows.push(line); continue; }
        const progress = progressLine(line, id);
        if (previous && progress && previous.key === progress.key &&
            progress.percent >= previous.percent &&
            (progress.stage ?? 0) >= (previous.stage ?? 0) &&
            (progress.count ?? 0) >= (previous.count ?? 0)) {
            rows.length = previousIndex + 1;
            rows[previousIndex] = line;
            previous = progress;
        } else {
            rows.push(line);
            previous = progress;
            previousIndex = rows.length - 1;
        }
    }
    return rows.join("\n");
}

/** Render the real captured output. Only repeated progress rows for the
 * selected repair utility are coalesced; no percentage is synthesized. */
export function formatTerminalOutput(raw: string, repairId = ""): string {
    return collapseProgress(renderConsole(raw), repairId);
}

export function repairElapsed(seconds: number): string {
    const s = Math.max(0, Math.floor(Number.isFinite(seconds) ? seconds : 0));
    const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60;
    const pad = (n: number) => String(n).padStart(2, "0");
    return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${pad(m)}:${pad(s % 60)}`;
}