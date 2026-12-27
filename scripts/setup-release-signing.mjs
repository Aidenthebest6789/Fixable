// Run ONCE locally. Only the public key belongs in the Git repository.
import { generateKeyPairSync } from "node:crypto";
import { mkdirSync, writeFileSync, readFileSync, realpathSync, existsSync } from "node:fs";
import { dirname, join, relative, resolve, isAbsolute, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { KEY_FILE, parsePublicKey, publicKeyText } from "./release-signature.mjs";
try {
  if (!process.argv[2]) throw new Error("Supply a private-key backup directory OUTSIDE the project.");
  if (parsePublicKey(readFileSync(KEY_FILE, "utf8"))) throw new Error("Publisher key already configured. Do not rotate it without a migration plan.");
  const root = realpathSync(resolve(dirname(fileURLToPath(import.meta.url)), ".."));
  const requested = resolve(process.argv[2]);
  const inside = (parent, child) => {
    const rel = relative(parent, child);
    return rel === "" || (!isAbsolute(rel) && rel !== ".." && !rel.startsWith(".." + sep));
  };
  if (inside(root, requested)) throw new Error("Private keys must be kept outside the repository.");
  mkdirSync(requested, { recursive: true, mode: 0o700 });
  const directory = realpathSync(requested);
  if (inside(root, directory)) throw new Error("Private keys must be kept outside the repository.");
  const path = join(directory, "fixable-release-private.pem");
  if (existsSync(path)) throw new Error("Private key already exists; refusing to overwrite it.");
  const { privateKey } = generateKeyPairSync("rsa", { modulusLength: 3072, publicExponent: 65537 });
  const pem = privateKey.export({ type: "pkcs8", format: "pem" });
  // Create the key first. If the second write fails, preserve it for recovery.
  writeFileSync(path, pem, { flag: "wx", mode: 0o600 });
  writeFileSync(KEY_FILE, publicKeyText(privateKey), { encoding: "utf8" });
  console.log("Generated a publisher key. Keep the PRIVATE key outside Git, backed up securely, and never share it.");
  console.log("Private key file: " + path);
  console.log("Public key pinned: security/update-public-key.txt");
} catch (e) {
  console.error("Signing setup failed:", e.message);
  process.exitCode = 1;
}
