// Version authority check shared by local release.ps1 and GitHub Actions.
// Node JSON parsing is intentional: npm lockfiles contain an empty-string package key
// that Windows PowerShell 5.1 ConvertFrom-Json cannot read.
import {readFileSync} from "node:fs";
import {fileURLToPath} from "node:url";
import {resolve,dirname} from "node:path";
const root=resolve(dirname(fileURLToPath(import.meta.url)),"..");
const read=name=>readFileSync(resolve(root,name),"utf8").replace(/^\uFEFF/,"");
const json=name=>JSON.parse(read(name));
const p=json("package.json"), lock=json("package-lock.json"), tauri=json("src-tauri/tauri.conf.json");
const cargo=read("src-tauri/Cargo.toml").match(/^version\s*=\s*"([^"]+)"[ \t]*$/m)?.[1];
const cargoLock=read("Cargo.lock").match(/\[\[package\]\]\r?\nname = "fixable"\r?\nversion = "([^"]+)"/)?.[1];
if(!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(p.version)||[lock.version,lock.packages?.[""]?.version,tauri.version,cargo,cargoLock].some(v=>v!==p.version)){
 console.error("Version mismatch: package.json, package-lock.json, tauri.conf.json, Cargo.toml and Cargo.lock must agree.");
 process.exit(1);
}
console.log(p.version);
