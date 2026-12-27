// Build-time license inventory; does not download arbitrary external license files.
// Includes available package license and notice texts. Maintainers must review
// upstream obligations and any missing/custom license before public distribution.
import { execFileSync } from "node:child_process";
import { readFileSync, existsSync, readdirSync, statSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve, join } from "node:path";
import { fileURLToPath } from "node:url";
const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const metadata = JSON.parse(execFileSync("cargo", ["metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], {cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024}));
const chunks = ["FIXABLE – THIRD-PARTY LICENSE NOTICES", "Generated from the locked Windows build dependencies and installed npm packages. Some dependencies are build-only. Review upstream notices and missing license texts before distribution. System libraries such as Windows and WebView2 are governed by their own terms.", ""];
const missing = [];
function inventory(name, version, license, folder, explicit) {
  const label = `${name}@${version}`;
  chunks.push("============================================================", label, "Declared license: " + (license || "Not declared; review required"));
  const files = new Set(readdirSync(folder, {withFileTypes: true}).filter(f => f.isFile() && /^(licen[cs]e|copying|notice|copyright|unlicense)(?:$|[._-])/i.test(f.name)).map(f => join(folder, f.name)));
  if (explicit && existsSync(resolve(folder, explicit))) files.add(resolve(folder, explicit));
  if (!license || !files.size) missing.push(label + (!license ? " (license not declared)" : " (license text not packaged)"));
  for (const path of [...files].sort()) {
    const st = statSync(path);
    if (!st.isFile() || st.size > 2 * 1024 * 1024) throw new Error("Unexpected license file: " + path);
    chunks.push("--- " + path.split(/[\\/]/).pop() + " ---", readFileSync(path, "utf8"));
  }
  chunks.push("");
}
for (const p of metadata.packages.sort((a,b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))) {
  if (!p.source) continue;
  inventory(p.name, p.version, p.license, dirname(p.manifest_path), p.license_file);
}
const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
for (const [key,p] of Object.entries(lock.packages)) {
  if (!key) continue;
  const folder = join(root,key), path=join(folder,"package.json");
  if (!existsSync(path)) continue; // uninstalled other-platform optional dependency
  const manifest = JSON.parse(readFileSync(path,"utf8"));
  inventory(manifest.name, manifest.version, manifest.license, folder);
}
const innoPath=process.argv[2];
if (innoPath && existsSync(innoPath)) {
  inventory("Inno Setup (installer engine)", "see compiler version", "InnoSetup (review upstream terms)", innoPath);
  chunks.push("Inno Setup source and terms: https://github.com/jrsoftware/issrc and https://jrsoftware.org/inno-setup");
}
chunks.push("=== MAINTAINER REVIEW: packages with absent metadata or packaged license text ===", ...missing, "");
mkdirSync(join(root,"release-dist"), {recursive:true});
writeFileSync(join(root,"release-dist","THIRD-PARTY-NOTICES.txt"), chunks.join("\n"), "utf8");
console.log(`Collected third-party notices. Review ${missing.length} missing-license-text/metadata entries in release-dist/THIRD-PARTY-NOTICES.txt before release.`);
