# Fixable security and reliability review

Reviewed the supplied Fixable(3).zip, version 0.1.9. This is a source-code review, not a penetration test or a certification of security.

## Fixed in this patch

- Installed release notes and version no longer derive from pending GitHub release metadata. They are compiled into the app. A debug build continues to show local development changes, as expected.
- Download and installation are independent stages. A downloaded installer does not change the running program. Restart revalidates the official immutable release and checks the staged executable against the expected SHA-256 before launching.
- Automatic download/install/restart is opt-in, defaults to off and is stored in HKLM. Automatic installation does not start while the app is minimized or hidden. Maintenance operations can block both update stages. Checking for updates is separately configurable.
- Downloaded installers are prepared in protected Program Files; closing Fixable normally before installation discards the prepared download. Restart or download failures do not claim that an update was installed.
- Storage browsing rejects redirected/reparse-point roots. Duplicate hashing opens the file without following reparse points and checks its identity, sharing and hard-link status.
- The maintenance gate now remains held until Windows Installer completes or closes. MSI uninstall uses /norestart to prevent an unexpected Windows restart.
- The installer builder no longer accepts -SkipBuild, which could package a stale release binary under a new version number.
- Missing installer source files and PNG app icons are restored. The installer files are based on the previous branded installer source from this conversation; compare them against any newer local customizations before overwriting.

## Remaining risks and priorities

| Priority | Finding | Recommended next step |
| --- | --- | --- |
| High | Update trust relies on the GitHub repository, CI and GitHub's immutable release metadata and SHA-256 digests. These defend against corrupted or changed downloads, not a compromised publisher or build pipeline. | Sign installer binaries with Authenticode and verify a release signature using an independently pinned publisher public key. Enforce 2FA and protected branches/tags. |
| High | The entire Tauri app runs elevated. A future frontend or IPC vulnerability would have a large impact. A confirmation boolean is not an operating-system privilege boundary. | Move privileged operations into a small, independently validated helper and run the UI without admin privileges. |
| High | CI jobs use mutable action references such as @v4 and @stable. A compromised action could alter the executable before verification. | Pin third-party actions to reviewed full commit hashes and keep them updated. |
| Medium | Repair jobs keep full stdout and stderr bytes in memory even though the live terminal displays only a bounded tail. Very large output can consume substantial RAM. | Bound in-memory capture; stream optional exports to a controlled file with an explicit size cap. |
| Medium | Process termination relies partly on path/name checks. Those are not a comprehensive way to recognize safety-critical processes across Windows versions and third-party products. | Validate process ownership, identity, protection status and criticality before allowing termination. |
| Medium | Changed legal terms still require acceptance. Cancelling or failing the installer may leave the original app closed; it can be reopened from the Start menu. | Add an explicit installer result/recovery handoff. Never silently accept new terms. |
| Unknown | Dependency vulnerabilities and Windows-only behavior have not been independently verified. | Run npm audit, cargo audit, and Windows build/test/install smoke tests. |

The existing release workflow retains a versioned compatibility asset for older installed clients. The public installer remains Fixable-Setup.exe. GitHub releases must be immutable for the updater to accept them.

## Validation

TypeScript type checking and frontend compilation passed. The existing 18 Node tests passed (release staging and repair terminal). A mocked desktop frontend test passed: installed version and installed release notes stayed unchanged during update discovery/download; manual restart requested installation only after verified download; a simulated maintenance block was handled; opt-in automatic installation requested download followed by install. These mocks do not execute Windows APIs or a real installer.

Rust compilation, cargo test, Inno compilation and Windows installation could not be run in the review environment. Test these on Windows before publishing.

From the project root:

    npm ci
    npm run check
    npm run build
    cargo test --locked
    .\build-installer.ps1

For dependency checks (internet required):

    npm audit
    cargo install cargo-audit --locked
    cargo audit

Use the actual installed release from the Start menu for update testing; cargo run intentionally runs the latest local source. Test with an older installed version and a newer published immutable release. For a normal release after verification:

    .\update.ps1 "Improved verified updates and security"

No version numbers, tags, or live GitHub releases were changed by this patch.
