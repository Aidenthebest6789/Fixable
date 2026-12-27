import {test} from "node:test";
import assert from "node:assert/strict";
import {mkdtempSync,mkdirSync,writeFileSync,readFileSync,readdirSync,rmSync,existsSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {createHash} from "node:crypto";
import {stageRelease,releaseAssetNames} from "./stage-release.mjs";

const version="0.1.8", repo="Aidenthebest6789/Fixable";
const alias="Fixable-Setup.exe", legacy=`Fixable-Setup-v${version}.exe`;
function fixture(t,manifestName=legacy) {
  const base=mkdtempSync(join(tmpdir(),"fixable-stage-test-"));
  t.after(()=>rmSync(base,{recursive:true,force:true}));
  const inputDirectory=join(base,"release-dist"), outputDirectory=join(inputDirectory,"release-upload"), notesPath=join(base,"Release note.md");
  mkdirSync(inputDirectory);
  const bytes=Buffer.from("mock installer bytes only");
  writeFileSync(join(inputDirectory,alias),bytes);
  writeFileSync(join(inputDirectory,`Fixable-v${version}.zip`),Buffer.from([0x50,0x4b,3,4,1,2,3,4]));
  writeFileSync(notesPath,"- Fixed publishing stage.\n");
  writeFileSync(join(inputDirectory,"Release note.md"),readFileSync(notesPath));
  const manifest={schema:1,installer_kind:"inno-v1",version,name:manifestName,url:`https://github.com/${repo}/releases/download/v${version}/${manifestName}`,size:bytes.length,sha256:createHash("sha256").update(bytes).digest("hex")};
  writeFileSync(join(inputDirectory,"latest.json"),JSON.stringify(manifest));
  return {base,bytes,manifest,params:{version,inputDirectory,outputDirectory,notesPath}};
}
test("stages exactly five verified assets, including identical compatibility EXE",t=>{
  const {params,bytes}=fixture(t);
  assert.equal(stageRelease(params).length,5);
  assert.deepEqual(readdirSync(params.outputDirectory).sort(),releaseAssetNames(version).sort());
  assert.deepEqual(readFileSync(join(params.outputDirectory,alias)),bytes);
  assert.deepEqual(readFileSync(join(params.outputDirectory,legacy)),bytes);
  assert.equal(JSON.parse(readFileSync(join(params.outputDirectory,"latest.json"))).name,legacy);
  // A local repeat build can replace the generated stage.
  assert.equal(stageRelease(params).length,5);
});
test("accepts a valid single-name manifest and canonicalizes the legacy alias",t=>{
  const {params,manifest}=fixture(t,alias);
  stageRelease(params);
  const staged=JSON.parse(readFileSync(join(params.outputDirectory,"latest.json")));
  assert.equal(staged.name,legacy);
  assert.equal(staged.sha256,manifest.sha256);
  assert.equal(staged.size,manifest.size);
  assert.ok(staged.url.endsWith("/"+legacy));
});
test("rejects altered installer or mismatched version without a stage",t=>{
  const {params,manifest}=fixture(t);
  writeFileSync(join(params.inputDirectory,alias),"altered");
  assert.throws(()=>stageRelease(params),/mismatch/);
  assert.equal(existsSync(params.outputDirectory),false);
  writeFileSync(join(params.inputDirectory,alias),"mock installer bytes only");
  writeFileSync(join(params.inputDirectory,"latest.json"),JSON.stringify({...manifest,version:"0.0.1"}));
  assert.throws(()=>stageRelease(params),/mismatch/);
});
test("rejects wrong release URL and missing or edited notes",t=>{
  const {params,manifest}=fixture(t);
  writeFileSync(join(params.inputDirectory,"latest.json"),JSON.stringify({...manifest,url:"https://example.invalid/fixable.exe"}));
  assert.throws(()=>stageRelease(params),/mismatch/);
  writeFileSync(join(params.inputDirectory,"latest.json"),JSON.stringify(manifest));
  writeFileSync(join(params.inputDirectory,"Release note.md"),"changed");
  assert.throws(()=>stageRelease(params),/differs/);
});
test("refuses to replace an output directory with unrelated files",t=>{
  const {params}=fixture(t);
  mkdirSync(params.outputDirectory);
  writeFileSync(join(params.outputDirectory,"user-file.txt"),"keep");
  assert.throws(()=>stageRelease(params),/unrelated/);
  assert.equal(readFileSync(join(params.outputDirectory,"user-file.txt"),"utf8"),"keep");
});
