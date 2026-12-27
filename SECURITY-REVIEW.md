# Fixable security and performance update

Baseline: supplied Fixable(4).zip (0.1.10). Source-level review and frontend tests, not a security certification.

## Publisher setup — important

The previous updater trusted GitHub release integrity and hashes, which a compromised publisher could also change.
This patch adds an independently pinned RSA-3072 publisher key and a detached SHA-256/RSA signature of the exact
manifest bytes. When a public key is configured, the Windows updater requires a valid signature before accepting an
update. It continues to enforce the stable immutable GitHub release, tag, size, asset identity and SHA-256 checks.

Generate your publisher key **once** from a trusted, non-elevated PowerShell terminal in the Fixable project:

```powershell
npm ci
node scripts/setup-release-signing.mjs "$env:USERPROFILE\.fixable-signing"
npm run check
cargo test --locked
.\update.ps1 "Improved security and performance dashboard"
```

Do not commit, upload or put the generated private PEM in a GitHub secret. Keep a protected, encrypted backup outside
the repo. The public key in security/update-public-key.txt belongs in Git. Do not regenerate the key after shipping a
signed client: installed clients pin the old public key and would reject the new key. Key rotation requires a separately
planned migration. You can use FIXABLE_SIGNING_KEY_FILE locally to point to your existing private PEM.

The unconfigured placeholder deliberately preserves the previous update system, but **does not provide independent
publisher authentication**. Configure it before publishing this update. The usual update.ps1 command in signed mode
builds and signs release files locally, pushes the version and tag, waits for the tagged Windows CI checks, and uploads
the locally signed files to an immutable release. GitHub does not get the private key or decide what bytes are signed.
Both public and legacy installer names remain available, plus latest.json, Release-note.md, the release ZIP and
latest.json.sig. Enable release immutability in repository settings. If CI or upload fails, inspect the tag and any draft
before retrying; never overwrite an immutable published release. The local stage must match the tag.

The first release containing the pinned key is a trust bootstrap: older installed versions still accept the previous
GitHub checks and cannot enforce the new signature. Install the first signed release from a trusted copy. Subsequent
signed clients will reject a forged manifest or modified installer even if GitHub is compromised. This does not protect
a compromised local build computer or stolen private key; the website's direct download also does not independently
verify an installer. This is not Authenticode signing and does not remove Windows SmartScreen warnings.

## Reduced privileges and bounded resources

The normal WebView and app run as the current standard user. System repair uses a narrowly allowlisted UAC helper,
fixed Windows utility paths, bounded streamed stdout and stderr (4 MiB retained per stream) and an output-only local
repair pipe. Partial SFC exports are marked. The updater stages user-local bytes, then the elevated helper independently
validates the official release and copies verified bytes into the protected installation directory before running the
installer. UAC is still required when Windows requires it; auto update cannot bypass approval. If a relaunch is declined
or fails, reopen Fixable from Start. Machine-wide startup entries and protected cleanup may require Windows tools or
be unavailable without elevated access. No general-purpose elevated shell is exposed to the UI.

GitHub Actions references are pinned to full commits; the runner's operating system/toolchain and installer acquisition
are still external dependencies. Review dependency updates and use protected branches/tags, strong authentication and
trusted local builds. A source review does not prove that every vulnerability is fixed.

## Monitoring limitations

Performance history is bounded and stored only in memory. CPU usage is a sampled Windows counter, not a literal
instantaneous value; GPU usage estimates the busiest GPU engine. Hardware counters and temperatures depend on drivers,
permissions and sensors. Unsupported readings are unavailable rather than fabricated. Drive SMART data and battery
wear are only shown when Windows exposes the needed information. The overlay runs only when enabled and Fixable
is running. Alerts are in-app, not Windows toast notifications; diagnostic suggestions never automatically run repairs.
Network state uses the Windows connectivity hint and multiple consecutive explicit offline samples. Local-only,
constrained or unknown status does not lock navigation. No connectivity detector can guarantee 99.9999999% accuracy.
Legacy firmware is flagged because Windows 11's official hardware requirements call for UEFI/Secure Boot capability.

## Validation and rollout

TypeScript and production frontend build and Node unit tests are checked in the provided environment.
Windows-only Rust compilation/test, UAC, native hardware sensors, installer compilation and a complete live release
cannot be validated here. Run from a normal Windows PowerShell (not as Administrator):

```powershell
npm run check
npm run build
cargo test --locked
cargo run
.\build-installer.ps1
```

Test the installed EXE (not cargo run) from Start. Check UAC acceptance and cancellation, repair progress, signed
update rejection on modified manifest, update download without installing, restart, and offline/reconnect. Test a second
signed release on a machine with the trusted pinned build. Before public distribution also run npm audit and cargo audit
(with cargo-audit installed), and test monitoring on several Windows systems.

Missing installer source/branding assets in this upload were restored from the earlier supplied project; review those
against any newer local changes before replacing. No live GitHub changes or version bumps were made.