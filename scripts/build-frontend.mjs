// Build static frontend assets for direct cargo run, with no server or extra process
// left running. Uses the project's existing TypeScript and Vite dependencies.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(root, "dist");
const stamp = join(root, "src-tauri", "target", "fixable-frontend-cache.json");
const tsc = join(root, "node_modules", "typescript", "bin", "tsc");
const vite = join(root, "node_modules", "vite", "bin", "vite.js");
const force = process.argv.includes("--force");

function hashEntries(paths) {
  const hash = createHash("sha256");
  function add(path) {
    const info = statSync(path);
    const name = relative(root, path).split(sep).join("/");
    if (info.isDirectory()) {
      hash.update("dir\0" + name + "\0");
      for (const entry of readdirSync(path).sort()) add(join(path, entry));
    } else if (info.isFile()) {
      hash.update("file\0" + name + "\0" + info.size + "\0");
      hash.update(readFileSync(path));
    }
  }
  for (const path of paths) add(path);
  return hash.digest("hex");
}

function execute(script, args) {
  const result = spawnSync(process.execPath, [script, ...args], { cwd: root, stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`Frontend command failed: ${relative(root, script)} (exit ${result.status ?? result.signal})`);
}

try {
  if (!existsSync(tsc) || !existsSync(vite)) {
    throw new Error("Frontend dependencies are missing. Run npm ci once in the Fixable project folder.");
  }
  const sources = [
    "index.html", "src", "Release note.md", "tsconfig.json", "package.json", "package-lock.json",
    "scripts/build-frontend.mjs", "node_modules/typescript/package.json",
    "node_modules/vite/package.json"
  ].map(name => join(root, name));
  for (const name of ["public", "vite.config.ts", "vite.config.js", "vite.config.mts", "vite.config.mjs", "vite.config.cts", "vite.config.cjs"]) {
    const path = join(root, name);
    if (existsSync(path)) sources.push(path);
  }
  const input = hashEntries(sources);
  let cached = null;
  try { cached = JSON.parse(readFileSync(stamp, "utf8")); } catch { /* First build or invalid cache. */ }
  if (!force && cached?.node === process.version && cached?.input === input &&
    existsSync(join(dist, "index.html")) && cached.output === hashEntries([dist])) {
    console.log("Fixable frontend is up to date.");
  } else {
    console.log("Building Fixable frontend...");
    execute(tsc, ["--noEmit"]);
    execute(vite, ["build"]);
    if (!existsSync(join(dist, "index.html"))) throw new Error("Frontend build did not produce dist/index.html");
    mkdirSync(dirname(stamp), { recursive: true });
    writeFileSync(stamp, JSON.stringify({ node: process.version, input, output: hashEntries([dist]) }));
  }
} catch (error) {
  console.error("Fixable frontend:", error instanceof Error ? error.message : error);
  process.exitCode = 1;
}