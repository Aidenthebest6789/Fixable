// Prepare exactly the assets the publish job expects, from a successful local build.
// No network, GitHub credentials, version bumps, or publication happen here.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import {
  existsSync, lstatSync, readFileSync, readdirSync, copyFileSync,
  mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = "Aidenthebest6789/Fixable";
const VALID_VERSION = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const sha256 = bytes => createHash("sha256").update(bytes).digest("hex");

export function releaseAssetNames(version) {
  if (!VALID_VERSION.test(version)) throw new Error("Invalid release version.");
  return ["Fixable-Setup.exe", `Fixable-Setup-v${version}.exe`, `Fixable-v${version}.zip`, "latest.json", "Release-note.md"];
}
function readOrdinaryFile(path, max) {
  const st = lstatSync(path);
  if (!st.isFile() || st.size <= 0 || st.size > max) throw new Error(`Invalid release file: ${path}`);
  return readFileSync(path);
}
function verifyExistingStage(path) {
  if (!lstatSync(path).isDirectory()) throw new Error(`Not a normal generated directory: ${path}`);
  for (const entry of readdirSync(path, { withFileTypes: true })) {
    const generated = /^(?:Fixable-Setup(?:-v\d+\.\d+\.\d+)?\.exe|Fixable-v\d+\.\d+\.\d+\.zip|latest\.json(?:\.sig)?|Release-note\.md)$/.test(entry.name);
    if (!entry.isFile() || !generated) throw new Error(`Refusing to replace staging directory containing an unrelated file: ${entry.name}`);
  }
}
export function stageRelease({ version, inputDirectory, outputDirectory, notesPath }) {
  const names = releaseAssetNames(version);
  const [publicName, legacyName, zipName, manifestName, noteName] = names;
  const tag = `v${version}`;
  const publicUrl = `https://github.com/${REPO}/releases/download/${tag}/${publicName}`;
  const legacyUrl = `https://github.com/${REPO}/releases/download/${tag}/${legacyName}`;

  const installer = readOrdinaryFile(join(inputDirectory, publicName), 128 * 1024 * 1024);
  const hash = sha256(installer);
  const manifest = JSON.parse(readOrdinaryFile(join(inputDirectory, manifestName), 64 * 1024).toString("utf8").replace(/^\uFEFF/, ""));
  // Recognize either exact official manifest name from a previous local packager.
  // Canonicalize the GitHub manifest to the versioned alias to preserve old clients.
  const validNameAndUrl =
    (manifest.name === legacyName && manifest.url === legacyUrl) ||
    (manifest.name === publicName && manifest.url === publicUrl);
  if (manifest.schema !== 1 || manifest.installer_kind !== "inno-v1" ||
    manifest.version !== version || !validNameAndUrl ||
    manifest.size !== installer.length || manifest.sha256 !== hash) {
    throw new Error("Installer/manifest mismatch; not staging or publishing unverified files.");
  }
  const zip = readOrdinaryFile(join(inputDirectory, zipName), 256 * 1024 * 1024);
  if (zip.length < 4 || zip[0] !== 0x50 || zip[1] !== 0x4b || zip[2] !== 0x03 || zip[3] !== 0x04) {
    throw new Error("The manual release ZIP is not a normal ZIP archive.");
  }
  const notes = readOrdinaryFile(join(inputDirectory, "Release note.md"), 64 * 1024);
  if (!notes.toString("utf8").trim() || !notes.equals(readOrdinaryFile(notesPath, 64 * 1024))) {
    throw new Error("Release note.md differs from the notes copied by the installer packager.");
  }
  const out = resolve(outputDirectory);
  if (existsSync(out)) verifyExistingStage(out);
  mkdirSync(dirname(out), { recursive: true });
  const stage = mkdtempSync(join(dirname(out), ".release-stage-"));
  let previous = null;
  try {
    writeFileSync(join(stage, publicName), installer, { flag: "wx" });
    copyFileSync(join(stage, publicName), join(stage, legacyName));
    writeFileSync(join(stage, zipName), zip, { flag: "wx" });
    writeFileSync(join(stage, noteName), notes, { flag: "wx" });
    const verifiedManifest = {
      schema: 1, installer_kind: "inno-v1", version,
      name: legacyName, url: legacyUrl, size: installer.length, sha256: hash,
    };
    writeFileSync(join(stage, manifestName), JSON.stringify(verifiedManifest, null, 2) + "\n", { flag: "wx" });
    if (sha256(readFileSync(join(stage, legacyName))) !== hash ||
      sha256(readFileSync(join(stage, publicName))) !== hash ||
      readdirSync(stage).length !== names.length) {
      throw new Error("Staged release assets do not match the installer.");
    }
    if (existsSync(out)) {
      // Never delete unrelated local files. If replacement fails, restore the previous stage.
      verifyExistingStage(out);
      const backupDir = mkdtempSync(join(dirname(out), ".release-backup-"));
      previous = join(backupDir, "previous");
      renameSync(out, previous);
    }
    try { renameSync(stage, out); }
    catch (error) {
      if (previous) {
        renameSync(previous, out);
        rmSync(dirname(previous), { recursive: true, force: true });
        previous = null;
      }
      throw error;
    }
    if (previous) rmSync(dirname(previous), { recursive: true, force: true });
    return names.map(name => join(out, name));
  } finally {
    if (existsSync(stage)) rmSync(stage, { recursive: true, force: true });
  }
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const version = execFileSync(process.execPath, [join(root, "scripts/version.mjs")], {
      cwd: root, encoding: "utf8",
    }).trim();
    if (process.env.GITHUB_REF_TYPE === "tag" && process.env.GITHUB_REF_NAME !== `v${version}`) {
      throw new Error("The GitHub tag does not match the project's current version.");
    }
    const files = stageRelease({
      version, inputDirectory: process.argv[2] ? resolve(process.argv[2]) : join(root, "release-dist"),
      outputDirectory: process.argv[3] ? resolve(process.argv[3]) : join(root, "release-dist", "release-upload"),
      notesPath: join(root, "Release note.md"),
    });
    console.log(`Verified ${files.length} assets for Fixable v${version}:\n` + files.join("\n"));
  } catch (error) {
    console.error("Fixable release staging:", error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}