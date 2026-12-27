use semver::Version;
use serde::{Deserialize, Serialize};

pub const REPOSITORY: &str = "Aidenthebest6789/Fixable";
pub const MAX_INSTALLER_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

#[derive(Deserialize)]
pub struct GithubRelease {
    id: u64,
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    immutable: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}
#[derive(Deserialize)]
struct GithubAsset {
    id: u64,
    name: String,
    size: u64,
    state: String,
    browser_download_url: String,
    digest: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Asset {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    #[serde(skip)]
    pub url: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Package {
    #[serde(flatten)]
    pub installer: Asset,
    #[serde(skip)]
    pub manifest: Asset,
    #[serde(skip)]
    pub signature: Option<Asset>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Update {
    #[serde(skip)]
    pub release_id: u64,
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub newer_version: bool,
    pub title: String,
    pub notes: String,
    pub published_at: Option<String>,
    pub release_tag: String,
    pub package: Option<Package>,
    pub asset_issue: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReleaseManifest {
    schema: u32,
    installer_kind: String,
    version: String,
    name: String,
    url: String,
    size: u64,
    sha256: String,
}
pub fn stable_tag(tag: &str) -> Result<Version, String> {
    let text = tag
        .strip_prefix('v')
        .ok_or("Expected a version tag such as v0.1.1")?;
    let v = Version::parse(text).map_err(|_| "Invalid release version")?;
    if !v.pre.is_empty() || !v.build.is_empty() || v.to_string() != text {
        return Err("Expected a stable semantic version".into());
    }
    Ok(v)
}
fn package_url(tag: &str, name: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}")
}
fn valid_sha256(digest: Option<&str>) -> Option<String> {
    let value = digest?.strip_prefix("sha256:")?;
    (value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}
fn asset(release: &GithubRelease, name: &str, max: u64) -> Result<Asset, String> {
    let mut matches = release.assets.iter().filter(|a| a.name == name);
    let a = matches
        .next()
        .ok_or_else(|| format!("Release is missing {name}."))?;
    let url = package_url(&release.tag_name, name);
    if matches.next().is_some() || a.state != "uploaded" || a.id == 0 || a.size == 0 || a.size > max
    {
        return Err(format!("Invalid or incomplete release asset: {name}"));
    }
    if a.browser_download_url != url {
        return Err(format!("Unrecognized download URL for {name}"));
    }
    let sha256 = valid_sha256(a.digest.as_deref())
        .ok_or_else(|| format!("GitHub did not provide a valid SHA-256 for {name}."))?;
    Ok(Asset {
        id: a.id,
        name: name.into(),
        size: a.size,
        sha256,
        url,
    })
}
fn find_package(release: &GithubRelease, latest: &Version) -> Result<Package, String> {
    if !release.immutable {
        return Err("This GitHub release is not immutable. Automatic installation is blocked; the publisher must enable release immutability and publish a new release.".into());
    }
    let signature = if crate::update_signature::required()? {
        let a = asset(release, crate::update_signature::SIG_NAME, crate::update_signature::SIG_BYTES)?;
        if a.size != crate::update_signature::SIG_BYTES {return Err("Invalid publisher signature size".into());}
        Some(a)
    } else {None};
    Ok(Package {
        installer: asset(
            release,
            &format!("Fixable-Setup-v{latest}.exe"),
            MAX_INSTALLER_BYTES,
        )?,
        manifest: asset(release, "latest.json", MAX_MANIFEST_BYTES)?,
        signature,
    })
}
pub fn interpret(release: GithubRelease, current: Version) -> Result<Update, String> {
    if release.draft || release.prerelease || release.id == 0 {
        return Err("No published stable release found".into());
    }
    let latest = stable_tag(&release.tag_name)?;
    let newer_version = latest > current;
    let (package, asset_issue) = match find_package(&release, &latest) {
        Ok(p) => (Some(p), None),
        Err(e) => (None, Some(e)),
    };
    Ok(Update {
        release_id: release.id,
        available: newer_version && package.is_some(),
        newer_version,
        current: current.to_string(),
        latest: latest.to_string(),
        title: release.name.unwrap_or_else(|| release.tag_name.clone()),
        notes: release.body.unwrap_or_default(),
        published_at: release.published_at,
        release_tag: release.tag_name,
        package,
        asset_issue,
    })
}
pub fn same_candidate(a: &Update, b: &Update) -> Result<(), String> {
    if !a.available
        || !b.available
        || a.release_id != b.release_id
        || a.release_tag != b.release_tag
        || a.package != b.package
    {
        return Err(
            "The release changed since the check. No installer was launched; check again.".into(),
        );
    }
    Ok(())
}
pub fn verify_manifest(candidate: &Update, data: &[u8]) -> Result<(), String> {
    let p = candidate
        .package
        .as_ref()
        .ok_or("No verified release package")?;
    let m: ReleaseManifest =
        serde_json::from_slice(data).map_err(|_| "Invalid custom installer manifest")?;
    if m.schema != 1
        || m.installer_kind != "inno-v1"
        || m.version != candidate.latest
        || m.name != p.installer.name
        || m.url != p.installer.url
        || m.size != p.installer.size
        || m.sha256.to_ascii_lowercase() != p.installer.sha256
    {
        return Err(
            "Release manifest and GitHub installer metadata disagree. No installer was launched."
                .into(),
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> GithubRelease {
        let tag = "v0.10.0";
        GithubRelease {
            id: 1,
            tag_name: tag.into(),
            name: None,
            body: None,
            published_at: None,
            draft: false,
            prerelease: false,
            immutable: true,
            assets: ["Fixable-Setup-v0.10.0.exe", "latest.json", crate::update_signature::SIG_NAME]
                .iter()
                .enumerate()
                .map(|(i, n)| GithubAsset {
                    id: (i + 1) as u64,
                    name: n.to_string(),
                    size: if *n == crate::update_signature::SIG_NAME { crate::update_signature::SIG_BYTES } else { 1234 },
                    state: "uploaded".into(),
                    browser_download_url: package_url(tag, n),
                    digest: Some(format!("sha256:{}", "a".repeat(64))),
                })
                .collect(),
        }
    }
    fn current() -> Version {
        Version::parse("0.9.0").unwrap()
    }
    fn manifest(u: &Update) -> serde_json::Value {
        let p = &u.package.as_ref().unwrap().installer;
        serde_json::json!({"schema":1,"installer_kind":"inno-v1","version":u.latest,"name":p.name,"url":p.url,"size":p.size,"sha256":p.sha256})
    }
    #[test]
    fn valid_release() {
        assert!(interpret(fixture(), current()).unwrap().available)
    }
    #[test]
    fn rejects_mutable() {
        let mut r = fixture();
        r.immutable = false;
        assert!(!interpret(r, current()).unwrap().available)
    }
    #[test]
    fn requires_both_hashes() {
        for i in 0..2 {
            let mut r = fixture();
            r.assets[i].digest = None;
            assert!(!interpret(r, current()).unwrap().available)
        }
    }
    #[test]
    fn rejects_missing_duplicate_oversized_and_wrong_url() {
        let mut r = fixture();
        r.assets.remove(1);
        assert!(!interpret(r, current()).unwrap().available);
        let mut r = fixture();
        r.assets[0].size = MAX_INSTALLER_BYTES + 1;
        assert!(!interpret(r, current()).unwrap().available);
        let mut r = fixture();
        r.assets[0].browser_download_url = "https://elsewhere.invalid/installer.exe".into();
        assert!(!interpret(r, current()).unwrap().available);
        let mut r = fixture();
        let extra = fixture().assets.remove(0);
        r.assets.push(extra);
        assert!(!interpret(r, current()).unwrap().available);
    }
    #[test]
    fn rejects_preview_and_downgrade() {
        let mut r = fixture();
        r.prerelease = true;
        assert!(interpret(r, current()).is_err());
        assert!(
            !interpret(fixture(), Version::parse("0.10.0").unwrap())
                .unwrap()
                .available
        );
        assert!(
            !interpret(fixture(), Version::parse("1.0.0").unwrap())
                .unwrap()
                .available
        )
    }
    #[test]
    fn manifest_matches_every_field() {
        let u = interpret(fixture(), current()).unwrap();
        let m = manifest(&u);
        assert!(verify_manifest(&u, &serde_json::to_vec(&m).unwrap()).is_ok());
        for (k, v) in [
            ("installer_kind", serde_json::json!("nsis")),
            ("schema", serde_json::json!(2)),
            ("version", serde_json::json!("9.0.0")),
            ("size", serde_json::json!(7)),
            ("name", serde_json::json!("other.exe")),
            ("sha256", serde_json::json!("wrong")),
            ("url", serde_json::json!("https://example.com")),
        ] {
            let mut x = m.clone();
            x[k] = v;
            assert!(
                verify_manifest(&u, &serde_json::to_vec(&x).unwrap()).is_err(),
                "{k}"
            );
        }
    }
    #[test]
    fn candidate_change_rejected() {
        let a = interpret(fixture(), current()).unwrap();
        let mut b = a.clone();
        assert!(same_candidate(&a, &b).is_ok());
        b.release_id += 1;
        assert!(same_candidate(&a, &b).is_err());
    }
}