# Code signing policy

SignPath Foundation application pending. Fixable does not claim to be accepted or signed by SignPath until the service is approved and activated.

<!-- SIGNPATH-CREDIT -->

Upon approved production activation, SignPath attribution will be displayed here.

## Team responsibilities

- Authors/committers: [Aidenthebest6789](https://github.com/Aidenthebest6789)
- Reviewers: [Aidenthebest6789](https://github.com/Aidenthebest6789)
- Release/signing approvers: [Aidenthebest6789](https://github.com/Aidenthebest6789)

These are the proposed roles for the current repository owner; the maintainer must confirm them or update this list before application. Every external contribution requires review. All team members must use MFA for GitHub and SignPath. Each production signing request must be reviewed and manually approved; no signing bot may approve requests. Review the exact commit, build scripts, dependencies, artifact metadata and release changes before approval.

## Release integrity

The public source repository is [Aidenthebest6789/Fixable](https://github.com/Aidenthebest6789/Fixable). Approved releases use GitHub-hosted Windows builds, SignPath origin verification, fixed product name/version restrictions, and immutable GitHub releases. The app's independent RSA update manifest signature is made locally; its private key is never sent to GitHub or SignPath. The signed installer and its compatibility alias have identical bytes. Download [the latest stable installer](https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe).

## Privacy

See the [desktop application privacy policy](PRIVACY.md) and [installer terms](installer/Terms-of-Service.txt). The separately hosted website has its own privacy policy. Report suspected security problems through [SECURITY.md](SECURITY.md).
