# Fixable Security and Performance Update

This is based off version 0.1.10. This has had a source level review and front end testing. This is **NOT a security certification**. There may still be other vulnerabilities.

## Highlights

- Signed Updates - Once the publisher key is set the updater will reject any update that does not have a valid publishers signature.
- Reduced Privilege - Runs as a normal user with a very restricted UAC helper for doing system repairs.
- Performance Monitoring - Bounded in memory history that returns an unavailable value if the metric is not supported.

## Signing the update

The previous approach was to use the GitHub release integrity and hash which a bad guy could change. Now fixable can use an independent RSA-3072 key to validate a detached SHA-256/RSA signature on the actual bytes of the manifest. All the other checks still apply(stable release, tag, size, asset sha-256 match up ).

> [!IMPORTANT]
> Make sure the key is set prior to publishing this update. If not then it reverts back to the old update mechanism and there is no publisher validation.

### What signing does not cover

- The first time something is signed, the older installs will not honour the new signature. Please install from a known good source.
- Signatures can’t prevent a compromised build computer or a stolen key.
- Downloads from websites are not verified independently.
- This is not Windows Authenticode signing, therefore the SmartScreen warning will remain.

## Reduced Privileges and Resource Limits

- The app and WebView run under the current standard user. There is no general purpose elevated shell exposed to the UI.
- For system repair an allow listed UAC helper is used, along with fixed paths for the Windows utilities and an output only local pipe.
- Output from repair is streamed and kept to a max of 4 MiB per stdout|stderr. Partial SFC exports are noted.
- Updater puts files in place locally. Then the elevated helper verifies the real release and copies the verified bytes into the protected directory to run the installer.
- Auto update cannot get around UAC. If a relaunch is refused or fails, then re-open Fixable from start.
- With no elevation some features such as machine wide startup entries and clean up might not be available and require Windows tools.

GitHub Actions are pinned to the full commit hash. The runners OS, toolchain and installer download are still external dependencies.

## Monitoring Limitations

- CPU usage is a sample, not an instant value.
- GPU usage is an estimation based on the busier GPU engine.
- Temperatures and other hardware counters rely upon driver, permission and sensor support.
- Drive SMART info and battery wear will show if Windows exposes it.
- Overlay works only when enabled and fixable is running.
- Alerts are shown in the app, not as a notification and do not auto repair.
- Network status is based upon the windows connectivity hint and reoccurring offline events and may be incorrect. Local only, limited and unknown statuses do not prevent navigation.
- Legacy firmware is flagged as it’s required for windows 11 to have UEFI and secure boot.

## Maintainer Release Guide

### 1. Setup the signing key (one time only)

In a **non-administrator** powershell window in the project folder:

```powershell
npm ci
node scripts/setup-release-signing.mjs "$env:USERPROFILE\.fixable-signing"
```

- Commit the public key (`security/update-public-key.txt`)
- **NEVER** commit or upload the private `.PEM` or put it in a github secret. Keep a secure encrypted copy elsewhere.
- If using an existing key then set `FIXABLE_SIGNING_KEY_FILE=<path>`
- Once a version is signed do not regenerate the key otherwise the clients will not accept the new one. Plan a migration.

### 2. Check before publish

The frontend type checks and the prod build and node tests are done but the windows stuff (rust compile + test, uac, sensors, installer compile, full release) have **not been checked yet**

```powershell
npm run check
npm run build
cargo test --locked
cargo run
npm audit
cargo audit  # requires cargo-audit
.\build-installer.ps1
```

Install the exe and then start it (from start - not with `cargo run`). Make sure that:

- [ ] UAC ok (accept and cancel)
- [ ] repair works
- [ ] restarts, goes offline, back online
- [ ] monitors on various windows

### 3. Publish

Enable release immutability in the repo settings and use protected branches and tags and strong auth. Run:

```powershell
.\update.ps1 "Improved security and performance dashboard"
```

This will build and sign the files locally, push the version and tag and wait for windows CI to complete then upload the signed files into an immutable release. The private key never goes to github.

The release consists of the files: pub and old style installers, zip, `latest.json`, `latest.json.sig` and `Release-note.md`.

Should CI or the upload fail then have a look at the tag and the draft release. The local staged files need to match the tag. **NEVER overwrite an immutable release**.

### 4. Test Updates

From a machine running a known good signed build publish another signed release and test that:

- [ ] An update can be downloaded but not installed.
- [ ] The update installs ok.
- [ ] A modified manifest is rejected.