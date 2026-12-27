# SignPath Foundation setup for Fixable

This integration prepares Fixable for review by SignPath Foundation, not an approval or a certificate. SignPath requires an actively maintained, already released, documented OSS project with verifiable reputation, no proprietary components other than permitted system libraries, and no malware/PUP/security bypass or exploitable-vulnerability scanning features. The Foundation alone decides whether the project qualifies. Its OSS production signing requests require human approval, including each step in this installer chain.

Official resources:
- Eligibility and rules: https://signpath.org/terms
- Application: https://signpath.org/apply
- GitHub integration: https://docs.signpath.io/trusted-build-systems/github
- Metadata restrictions: https://docs.signpath.io/artifact-configuration/reference
- API: https://docs.signpath.io/build-system-integration
- Inno signed uninstaller: https://jrsoftware.org/inno-setup/documentation/topic_setup_signeduninstaller.htm

## 1. Before applying

1. Review the MIT license: by publishing it you grant the public the permissions in LICENSE. Confirm that you own or have the authority to license **all** original Fixable code and assets (including icons/artwork), and confirm third-party licenses and redistribution requirements. Do not use a commercial dual license. Inno Setup is an upstream installer engine under its own license (SPDX InnoSetup); disclose the generated installer/uninstaller and confirm their eligibility with SignPath during review. The production workflow pins its compiler to the official 6.7.4 release and checks the upstream Authenticode publisher. Read the Inno terms and review all other upstream licenses; the project MIT license does not replace them. The included build-time third-party notice collector lists declared licenses and packaged license text; inspect any missing/custom notices and supply required notices before distribution. It is not a complete license/legal audit.
2. Confirm project roles in CODE-SIGNING-POLICY.md; list all real authors/committers, reviewers and approvers (the initial file assumes the GitHub owner is the sole maintainer). Enable MFA for each person's GitHub and SignPath accounts. Review every external contribution. Protect main and release tags against unauthorized changes, restrict workflow changes to trusted maintainers, enable GitHub immutable releases and private vulnerability reporting. Use GitHub rulesets compatible with the maintainer's release process.
3. Confirm actual desktop privacy behavior and installer disclosure. The patch turns automatic GitHub update checks off for new preferences (users can enable them in Software updates), retains existing explicit choices and keeps automatic installation opt-in. It does not add any telemetry. Review privacy separately for the Firebase website, including analytics if enabled: disclose actual collection, provide appropriate consent/disable controls, and link the desktop privacy policy. Add the **Code signing policy** link to the website home and download pages before applying. See docs/SIGNPATH-WEBSITE.html.
4. Review all privileged operations, warning/confirmation dialogs, uninstallation, project documentation and already published releases. Fixable is a maintenance application, not a security vulnerability scanner or security bypass tool. SignPath may ask for more changes or evidence of reputation. Do not misrepresent downloads, reviews, or user counts.
5. Commit and push this preparation patch (no new release/tag is required merely to submit the application):

   ```powershell
   cd C:\Users\aiden\Fixable
   npm ci
   npm run check
   cargo test --locked
   .\build-installer.ps1
   # Inspect release-dist\THIRD-PARTY-NOTICES.txt and the changes.
   git add -A
   git diff --cached --stat
   git commit -m "Prepare Fixable for SignPath open-source signing"
   git push origin main
   ```

   Ensure existing secret keys are not staged. Do not publish the locally built unsigned installer as a SignPath-signed release.

6. Apply at https://signpath.org/apply and provide truthful details about your project. Suggested description: “Fixable is a Windows 10/11 PC maintenance and performance monitoring application written in Rust, Tauri and TypeScript. It shows local metrics, supports selected Windows repairs and cleanup with confirmation, and downloads updates from public immutable GitHub releases. We want Authenticode signing for the application, its Inno Setup installer and the bundled uninstaller. The independent update manifest is signed locally.”
   - Source: https://github.com/Aidenthebest6789/Fixable
   - Public download: https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe
   - Releases: https://github.com/Aidenthebest6789/Fixable/releases
   - Website: https://fixable-web-browser.web.app
   - License: https://github.com/Aidenthebest6789/Fixable/blob/main/LICENSE
   - Code signing policy: https://github.com/Aidenthebest6789/Fixable/blob/main/CODE-SIGNING-POLICY.md
   - Privacy: https://github.com/Aidenthebest6789/Fixable/blob/main/PRIVACY.md

## 2. After acceptance (one-time)

Sign in to https://app.signpath.io/ and follow the onboarding instructions supplied with your organization.

- Install the official SignPath GitHub App for the Fixable repository if requested, set up the predefined GitHub.com Trusted Build System and link it to the Fixable project. Require origin verification from the exact public repository and GitHub-hosted agents; allow only the designated production workflow and release tags where supported. Review the workflow/source before each signing approval. Use the real production certificate/policy from the Foundation, never a test certificate.
- Create/configure the following three artifact configurations (exact slugs used by the workflow), pasting each respective XML file:

| Artifact configuration slug | XML file | Signed archive entry |
|---|---|---|
| fixable-app | security/signpath/app.xml | fixable.exe |
| fixable-uninstaller | security/signpath/uninstaller.xml | Fixable-Uninstaller.exe |
| fixable-installer | security/signpath/installer.xml | Fixable-Setup.exe |

   The ZIP configurations require exact product name Fixable and the requested release version. All three must use the approved production signing policy, with timestamped Authenticode signatures and manual approval. SignPath may provision these settings itself; coordinate changes with its team.
- Create a dedicated SignPath CI user with **submitter only** access for the project/policy. Generate its API token. In GitHub > Settings > Environments, create `signpath-release`, restrict it to release tag pattern `v*`, and add environment secret `SIGNPATH_API_TOKEN`. You may also set the secret from your terminal with `gh secret set SIGNPATH_API_TOKEN --env signpath-release --repo Aidenthebest6789/Fixable` (paste when securely prompted). Never give the CI user approver privileges. The SignPath manual approval is mandatory even if you use GitHub environment protection.
- Keep a separate local personal SignPath API token with only the rights required to read approved requests/artifacts (user API token subject to your organization's permissions). Do not share or commit it. The finishing script prompts securely for this token when needed, or uses a Windows DPAPI-encrypted token saved by the optional one-time `-SaveLocalReadToken` switch (stored in your Windows profile outside Git, decryptable by your Windows account on this PC). Do not use the CI submission token for the local verifier if separate read access is available.
- From the project root, check your existing independent manifest key. For an already pinned key, do **not** regenerate it:

   ```powershell
   node scripts/release-signature.mjs --status
   # Only if the output is legacy AND you have never pinned a key:
   node scripts/setup-release-signing.mjs "$env:USERPROFILE\.fixable-signing"
   node scripts/release-signature.mjs --check-key "$env:USERPROFILE\.fixable-signing\fixable-release-private.pem"
   ```

   Keep the original private PEM securely backed up outside the repository. For a custom key path use the existing FIXABLE_SIGNING_KEY_FILE environment variable.

- Activate using the actual organization GUID and project/policy slugs from the SignPath dashboard. This generates the production workflow, pins the official action to a reviewed 40-character commit rather than a mutable tag, and activates the required credit in the code-signing policy. The credit should only be displayed after acceptance by SignPath.

   ```powershell
   .\setup-signpath.ps1 -OrganizationId "YOUR-ORGANIZATION-GUID" -ProjectSlug "fixable" -SigningPolicySlug "release-signing" -SaveLocalReadToken
   ```

   Replace placeholders and use the exact slugs assigned by SignPath. Review the official action source shown by the script; you can pass a reviewed `-ActionCommit` explicitly. The signer certificate's common display name defaults to SignPath Foundation; use the actual Foundation-provided display name via `-Publisher` only if confirmed by SignPath. Keep generated config and workflow together in Git; they contain identifiers, not credentials. To replace a revoked local read token, delete only `$env:LOCALAPPDATA\Fixable\SignPath\read-token.dpapi` and rerun setup with -SaveLocalReadToken; never delete or rotate the existing RSA updater key as part of that.

- Add the credit to the website and include the code signing policy link on all pages with download links. Keep the pending wording before activation. In GitHub list the project's signed-release policy in the repository description or README (the patch includes the README link). The local release publisher appends the policy link to each signed GitHub release automatically.
- Review the pipeline and test the first release from a clean Windows VM with the signed installer before recommending it to users. User consent for changed terms and normal UAC behavior are intentionally preserved, and a valid signature does not guarantee a SmartScreen reputation decision.

## 3. Every normal update

Edit Release note.md to describe the release. Run:
```powershell
.\update.ps1 "Your release description"
```
When asked, review/confirm the source changes. The release script creates the new tag and waits for the **SignPath Windows production signing** workflow. The Windows runner builds locked dependencies; a separate signature request is produced for the app, then the uninstaller, then the installer. Each request needs a manual approver. Review the source commit, exact GitHub Actions run, artifact provenance and parameters in SignPath before approving it. Do not approve an unexpected request. The workflow waits up to 90 minutes per request (GitHub job time limit applies).

After the successful run, the local script uses the DPAPI-encrypted token or prompts for the read token if needed, verifies the three independently retrieved SignPath requests against the exact local commit/tag, checks Authenticode publisher, version, timestamp and Windows trust, displays the signed installer path for pre-publication VM testing, then asks you to type the tag to authorize signing the update manifest. The original RSA key remains on your computer; GitHub receives only the manifest signature and verified release assets. The signed installer is packaged **after** signing, so SHA-256, ZIP, manifest and both installer filenames agree. No unsigned fallback is published after activation.

The public download remains https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe.
The compatibility filename, Release-note.md, ZIP, latest.json and latest.json.sig are preserved. The website and existing clients require no URL migration. If new installer terms differ, existing users will be prompted to accept them before the update installs.

Security limitation: origin information and human approval mitigate the pipeline compromise threat; they are not proof that all CI output matches a locally reproduced build. This SignPath workflow intentionally uses CI-built bytes because the free program requires verified build origin. Approvers must independently inspect the commit, CI and signing requests; the local manifest key must never be used on an unreviewed installer.

## 4. Recovery and verification

If a workflow fails, inspect GitHub Actions and SignPath; do not create new tags blindly, remove existing immutable releases or disable verification. If your terminal closed when the tag and successful SignPath run already exist, keep your trusted local checkout at the release commit and run:
```powershell
gh run list --workflow signpath-windows.yml --limit 5
gh run view YOUR_RUN_ID --log-failed
.\scripts\finish-signpath-release.ps1 -Tag v0.1.11 -RunId YOUR_RUN_ID
```
Replace both values. This will not overwrite an existing draft or public release. Review any partial upload manually before retrying. Failed/timed-out signing requests may need manual cancellation in SignPath; coordinate a safe retry rather than reusing a different version or silently overriding approvals. If the exact signing run fails because code needs a fix, commit the fix and publish a new, higher version after reviewing the stale tag; never move a published tag.

After install, verify in normal PowerShell:
```powershell
Get-AuthenticodeSignature "C:\Program Files\Fixable\fixable.exe" | Format-List Status,SignerCertificate,TimeStamperCertificate
Get-ChildItem "C:\Program Files\Fixable" -Filter "unins*.exe" | Get-AuthenticodeSignature | Format-List Path,Status,SignerCertificate
Get-AuthenticodeSignature ".\Fixable-Setup.exe" | Format-List Status,SignerCertificate,TimeStamperCertificate
```
Use the real downloaded installer path. Test a clean install, update from the previous version, standard-user UI, elevation for an explicitly requested repair, repair/uninstall, local repair copy and release-note display. This patch was not executed on a real Windows SignPath tenant; validate first-run Inno compilation, actual certificate display name, XML/policy setup, API origin format and entire signed release before claiming compliance.
