import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import ts from "typescript";

// Compile the same helper used by the app, without adding another dependency.
const source = readFileSync(new URL("../src/repair-terminal.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
});
const { formatTerminalOutput, repairElapsed } = await import(
    "data:text/javascript;base64," + Buffer.from(outputText).toString("base64")
);

test("normal Windows command output retains lines, spacing and Unicode", () => {
    assert.equal(formatTerminalOutput("SFC\r\n  Vérification ✓\r\n"), "SFC\n  Vérification ✓\n");
});
test("carriage-return progress updates replace older progress in the same line", () => {
    assert.equal(formatTerminalOutput("Beginning scan\r\nVerification 00%\rVerification 40%\rVerification 91%"), "Beginning scan\nVerification 91%");
});
test("backspace and CRLF are handled as a terminal", () => {
    assert.equal(formatTerminalOutput("Progress 12\b3%\r\nDone"), "Progress 13%\nDone");
});
test("ANSI color, line erasure and terminal hyperlink controls are not interpreted as HTML", () => {
    assert.equal(formatTerminalOutput("Scan 100%\r\x1b[2K\x1b[32mDone\x1b[0m"), "Done");
    assert.equal(formatTerminalOutput("\x1b]8;;https://example.invalid\x07Text\x1b]8;;\x07 <script>"), "Text <script>");
});
test("a partial terminal escape sequence waits for the next snapshot", () => {
    assert.equal(formatTerminalOutput("Progress 25%\r\x1b["), "Progress 25%");
    assert.equal(formatTerminalOutput("Progress 25%\r\x1b[2KProgress 26%"), "Progress 26%");
});
test("elapsed time does not invent progress and handles long repairs", () => {
    assert.equal(repairElapsed(0), "00:00");
    assert.equal(repairElapsed(65), "01:05");
    assert.equal(repairElapsed(3661), "1:01:01");
    assert.equal(repairElapsed(NaN), "00:00");
});

test("SFC newline progress is kept on one line across live snapshots", () => {
    const first = "Beginning verification phase\r\nVerification 1% complete.\r\n";
    assert.equal(formatTerminalOutput(first, "sfc_scan"), "Beginning verification phase\nVerification 1% complete.\n");
    const next = first + "Verification 2% complete.\r\nVerification 3% complete.";
    assert.equal(formatTerminalOutput(next, "sfc_scan"), "Beginning verification phase\nVerification 3% complete.");
    const finished = next + "\r\nVerification 100% complete.\r\nWindows Resource Protection did not find any integrity violations.\r\n";
    assert.equal(formatTerminalOutput(finished, "sfc_scan"), "Beginning verification phase\nVerification 100% complete.\nWindows Resource Protection did not find any integrity violations.\n");
});

test("extra blank lines between SFC percent ticks don't create more rows", () => {
    assert.equal(formatTerminalOutput("Starting\r\n\r\nVerification 1% complete.\r\n\r\nVerification 2% complete.\r\n\r\nVerification 3% complete.", "sfc_verify"),
        "Starting\n\nVerification 3% complete.");
});

test("DISM replaces an entire percentage bar with the actual latest bar", () => {
    assert.equal(formatTerminalOutput("Image Version: 10.0.22631\r\n[=     5.0%       ]\r\n[==== 45.5%       ]\r\n[===========100.0%===========]\r\nThe operation completed successfully.", "dism_restore"),
        "Image Version: 10.0.22631\n[===========100.0%===========]\nThe operation completed successfully.");
});

test("CHKDSK advances its current line without removing a new stage", () => {
    const a = "Progress: 10 of 100 done; Stage: 10%; Total: 2%; ETA: 0:03:00";
    const b = "Progress: 100 of 100 done; Stage: 100%; Total: 20%; ETA: 0:02:00";
    const c = "Progress: 1 of 100 done; Stage: 1%; Total: 21%; ETA: 0:01:59";
    const d = "Progress: 5 of 100 done; Stage: 5%; Total: 22%; ETA: 0:01:50";
    assert.equal(formatTerminalOutput([a, b, c, d].join("\r\n"), "disk_scan"), [b, d].join("\n"));
});

test("new phases, error reports and changing percentage metrics stay visible", () => {
    const text = "Verification 100% complete.\nVerification 0% complete.\nVerification 10% complete.\nError: 20% of files unreadable\nError: 30% of files unreadable\nVerification 30% complete.\nVerification 40% complete.";
    assert.equal(formatTerminalOutput(text, "sfc_scan"), "Verification 100% complete.\nVerification 10% complete.\nError: 20% of files unreadable\nError: 30% of files unreadable\nVerification 40% complete.");
});

test("non-repair logs and SFC report exports are not coalesced", () => {
    const text = "Verification 1% complete.\nVerification 2% complete.";
    assert.equal(formatTerminalOutput(text, "sfc_results"), text);
    assert.equal(formatTerminalOutput(text, "network_info"), text);
    assert.equal(formatTerminalOutput(text), text);
});

test("localized verification progress retains the last genuine reported percentage", () => {
    assert.equal(formatTerminalOutput("Überprüfung 1 % abgeschlossen.\nÜberprüfung 2 % abgeschlossen.", "sfc_verify"), "Überprüfung 2 % abgeschlossen.");
});