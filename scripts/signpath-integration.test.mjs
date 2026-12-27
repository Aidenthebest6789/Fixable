// Offline contract tests. These do not simulate SignPath or Windows Authenticode.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const read = p => readFileSync(new URL("../" + p, import.meta.url), "utf8");
const workflow = read(".github/signpath-windows.template.yml");
const release = read("release.ps1");
const finish = read("scripts/finish-signpath-release.ps1");
test("SignPath submits exactly three distinct, restrictive versioned artifacts", () => {
  for (const [slug,name] of [["app","fixable.exe"],["uninstaller","Fixable-Uninstaller.exe"],["installer","Fixable-Setup.exe"]]) {
    const xml=read(`security/signpath/${slug}.xml`);
    assert.ok(xml.includes('name="version" required="true"'));
    assert.ok(xml.includes(`path="${name}" product-name="Fixable" product-version="${'${version}'}"`));
    assert.equal((xml.match(/<authenticode-sign\s*\/>/g)||[]).length,1);
    assert.ok(workflow.includes(`artifact-configuration-slug: fixable-${slug}`));
  }
  assert.equal((workflow.match(/@__SIGNPATH_ACTION_SHA__/g)||[]).length,3);
  assert.equal((workflow.match(/wait-for-completion: true/g)||[]).length,3);
  assert.doesNotMatch(workflow,/contents:\s*write|pull_request|self-hosted/);
  assert.match(workflow,/environment: signpath-release/);
});
test("SignPath activation blocks the old automatic publisher and keeps independent manifest signing", () => {
  assert.match(read(".github/workflows/windows.yml"),/\$signing = 'signpath'/);
  assert.match(read(".github/workflows/windows.yml"),/needs\.build\.outputs\.signing == 'legacy'/);
  assert.match(release,/if \(\$signed -and !\$signPathEnabled\)/);
  assert.match(release,/finish-signpath-release\.ps1/);
  assert.match(finish,/https:\/\/app\.signpath\.io\/Api\/v1/);
  assert.match(finish,/origin\.repositoryData\.commitId/);
  assert.match(finish,/Get-AuthenticodeSignature/);
  assert.match(finish,/--sign-local/);
  assert.ok(!workflow.includes("FIXABLE_SIGNING_KEY_FILE"));
});
test("Inno sets matching product metadata and embeds separately signed uninstaller", () => {
  const iss=read("installer/Fixable.iss");
  const tauri=JSON.parse(read("src-tauri/tauri.conf.json"));
  assert.equal(tauri.productName,"Fixable");
  assert.match(iss,/VersionInfoProductName=Fixable/);
  assert.match(iss,/VersionInfoProductTextVersion=\{#AppVersion\}/);
  assert.match(iss,/SignedUninstaller=yes/);
  assert.match(iss,/SignedUninstallerDir=\{#SignPathUninstallerDir\}/);
  assert.match(iss,/Source: "\.\.\\LICENSE"/);
});

test("release requires committed SignPath files before version bumps or tag creation", () => {
  assert.match(release, /function Assert-CommittedReleaseFile/);
  assert.match(release, /'ls-tree', '--full-tree', '--name-only', 'HEAD', '--', \$Path/);
  assert.match(release, /\$tracked -cne \$Path/);
  assert.match(release, /'\.github\/signpath-windows\.template\.yml'/);
  const required = release.indexOf("foreach ($path in $requiredReleaseFiles) { Assert-CommittedReleaseFile $path }");
  const bump = release.indexOf("Invoke-Checked 'npm.cmd' @('version'");
  const tag = release.indexOf("Invoke-Checked 'git' @('tag', '-a'");
  assert.ok(required >= 0 && required < bump && bump < tag);
  assert.match(release, /Assert-CommittedReleaseFile 'security\/signpath-config\.json'/);
  assert.match(release, /Assert-CommittedReleaseFile '\.github\/workflows\/signpath-windows\.yml'/);
});
