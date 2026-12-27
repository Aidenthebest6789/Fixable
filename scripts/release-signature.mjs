// A detached RSA-3072/SHA-256 signature of the exact canonical latest.json bytes.
// Unconfigured releases deliberately retain the original five assets.
import { createPrivateKey, createPublicKey, sign, verify, constants } from "node:crypto";
import { readFileSync, writeFileSync, lstatSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const KEY_FILE = new URL("../security/update-public-key.txt", import.meta.url);
export const SIGNATURE_FILE = "latest.json.sig";
export function parsePublicKey(text) {
  const lines = text.split(/\r?\n/).map(s => s.trim()).filter(s => s && !s.startsWith("#"));
  if (!lines.length) return null;
  if (lines.length !== 2 || lines[0] !== "fixable-rsa3072-v1" ||
      !/^[89a-f][0-9a-f]{767}$/.test(lines[1]) || !/[13579bdf]$/.test(lines[1])) {
    throw new Error("Invalid pinned Fixable publisher public key.");
  }
  const n = Buffer.from(lines[1], "hex").toString("base64url");
  return createPublicKey({ key: { kty: "RSA", n, e: "AQAB" }, format: "jwk" });
}
export function publicKeyText(key) {
  const { kty, n, e } = createPublicKey(key).export({ format: "jwk" });
  if (kty !== "RSA" || e !== "AQAB") throw new Error("Expected RSA with exponent 65537.");
  const text = "fixable-rsa3072-v1\n" + Buffer.from(n, "base64url").toString("hex") + "\n";
  if (!parsePublicKey(text)) throw new Error("Invalid generated key.");
  return text;
}
const padding = constants.RSA_PKCS1_PADDING;
export function verifySignature(data, signature, publicKey) {
  return !!publicKey && signature.length === 384 &&
    verify("sha256", data, { key: publicKey, padding }, signature);
}
export function signManifest(data, pinnedKey, privatePem) {
  if (!pinnedKey || !privatePem?.trim()) throw new Error("Configured publisher key requires the local private key.");
  let signature;
  try {
    const privateKey = createPrivateKey(privatePem);
    signature = sign("sha256", data, { key: privateKey, padding });
  } catch {
    // Never print secret material or underlying parser diagnostics.
    throw new Error("Could not use the configured release signing private key.");
  }
  if (!verifySignature(data, signature, pinnedKey)) throw new Error("The signing key does not match the pinned publisher public key.");
  return signature;
}
export function signRelease(directory, keyText, privatePem) {
  const pinned = parsePublicKey(keyText);
  const path = join(directory, SIGNATURE_FILE);
  if (existsSync(path)) throw new Error("Unexpected existing signature; refusing to overwrite it.");
  if (!pinned) {
    if (privatePem?.trim()) throw new Error("Signing secret exists but no public key is pinned. Do not silently downgrade.");
    return false;
  }
  const manifest = join(directory, "latest.json");
  const st = lstatSync(manifest);
  if (!st.isFile() || st.size < 1 || st.size > 65536) throw new Error("Invalid manifest file.");
  const bytes = readFileSync(manifest);
  writeFileSync(path, signManifest(bytes, pinned, privatePem), { flag: "wx" });
  return true;
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const keyText = readFileSync(KEY_FILE, "utf8");
    if (process.argv[2] === "--status") {
      console.log(parsePublicKey(keyText) ? "signed" : "legacy");
    } else if (process.argv[2] === "--check-key") {
      const key = readFileSync(process.argv[3], "utf8");
      signManifest(Buffer.from("Fixable local signing key check"), parsePublicKey(keyText), key);
      console.log("Local signing key matched.");
    } else if (process.argv[2] === "--sign-local") {
      const directory = process.argv[3], key = readFileSync(process.argv[4], "utf8");
      if (!signRelease(directory, keyText, key)) throw new Error("No publisher key configured.");
      console.log("Local publisher signature generated and verified.");
    } else if (process.argv[2] === "--verify") {
      const directory = process.argv[3];
      if (!verifySignature(readFileSync(join(directory,"latest.json")),readFileSync(join(directory,SIGNATURE_FILE)),parsePublicKey(keyText))) throw new Error("Publisher signature invalid.");
      console.log("Publisher signature verified.");
    } else {
      throw new Error("Use --status, --check-key, --sign-local or --verify.");
    }
  } catch (e) {
    console.error("Release signing failed:", e.message);
    process.exitCode = 1;
  }
}
