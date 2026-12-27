import test from "node:test";
import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import { mkdtempSync, writeFileSync, readFileSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { parsePublicKey, publicKeyText, signManifest, signRelease, verifySignature } from "./release-signature.mjs";
const a = generateKeyPairSync("rsa", { modulusLength: 3072, publicExponent: 65537 }).privateKey;
const b = generateKeyPairSync("rsa", { modulusLength: 3072, publicExponent: 65537 }).privateKey;
const pem = k => k.export({ format: "pem", type: "pkcs8" }).toString();
const text = publicKeyText(a);
const publicKey = parsePublicKey(text);
const manifest = Buffer.from('{"version":"0.1.10","sha256":"fixture"}\n');
test("manifest signature is exact, pinned and 384 bytes", () => {
  const sig = signManifest(manifest, publicKey, pem(a));
  assert.equal(sig.length, 384);
  assert.equal(verifySignature(manifest, sig, publicKey), true);
  assert.equal(verifySignature(Buffer.concat([manifest, Buffer.from(" ")]), sig, publicKey), false);
  assert.equal(verifySignature(manifest, sig, parsePublicKey(publicKeyText(b))), false);
  assert.equal(verifySignature(manifest, sig.subarray(1), publicKey), false);
  sig[0] ^= 1;
  assert.equal(verifySignature(manifest, sig, publicKey), false);
});
test("pinning refuses malformed keys and missing or wrong secret", () => {
  assert.throws(() => parsePublicKey("fixable-rsa3072-v1\n1234"));
  assert.throws(() => signManifest(manifest, publicKey, ""));
  assert.throws(() => signManifest(manifest, publicKey, pem(b)));
});
test("legacy mode stays compatible; pinned mode signs without changing manifest", () => {
  const dir = mkdtempSync(join(tmpdir(), "fixable-sign-test-"));
  try {
    writeFileSync(join(dir, "latest.json"), manifest);
    assert.equal(signRelease(dir, "# no key\n", ""), false);
    assert.equal(existsSync(join(dir, "latest.json.sig")), false);
    assert.throws(() => signRelease(dir, "# no key", pem(a)));
    assert.throws(() => signRelease(dir, text, ""));
    assert.equal(signRelease(dir, text, pem(a)), true);
    assert.deepEqual(readFileSync(join(dir, "latest.json")), manifest);
    assert.equal(verifySignature(manifest, readFileSync(join(dir, "latest.json.sig")), publicKey), true);
    assert.throws(() => signRelease(dir, text, pem(a)));
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
