# Security policy

Fixable is a local Windows maintenance application. Never disable Windows security features to install or run it. Check the source, version, Authenticode signature (when available), and official release before running an installer. Report suspected vulnerabilities privately using GitHub Security > Report a vulnerability when enabled, or contact the repository owner without posting exploit details or personal data publicly.

Maintainers review all outside contributions and release changes, including workflow/action pins, dependency lockfiles, privileged helpers and file operations. Require MFA for GitHub and SignPath, minimal token permissions, protected release tags, and manual approval of every production signing request. The RSA update signing private key is stored outside the repository and CI and backed up securely. If a key, repository or signing account is compromised, stop publication, notify users and SignPath, revoke affected credentials and coordinate a secure recovery. Do not overwrite a published immutable release or silently rotate installed clients' pinned key.

Only the normal documented Windows repair and diagnostic operations are supported; Fixable does not offer arbitrary elevated shell commands, vulnerability exploitation, or security bypass functionality.
