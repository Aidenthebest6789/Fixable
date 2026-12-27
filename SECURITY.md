## Security Policy

Fixable is a windows maintenance application and some of its functions run at a high privilege level. Therefore we take security reports seriously.

Reporting a Vulnerability

Please do not report vulnerabilities via Public Issues, Discussions or Pull Requests.

Use the GitHub Private Vulnerability Reporting (Security > Report a vulnerability).

Alternatively if this is not available then contact the repo owner for a private method of doing this. Please do not include any exploits or personal information in the message.

Your report should contain:

The version of Fixable and Windows
What the problem is and what an attacker can do with it
Steps to reproduce (and a minimal PoC if possible)
Logs and Screenshots (no personal info)

## Supported Versions

The latest official version will have any necessary security fixes. Please update first if you can.

## Scope

Of particular interest would be reports of:

gaining higher privs via fixable or one of its helpers
bypassing the update signature check
unsafe file operations like modifying or deleting the wrong files
compromising the build, release or signing process.

Fixable only does what is documented - that is, normal Windows repair and diagnostics. It does not give you an elevated shell, allow you to exploit vulnerabilities or bypass security. If you find a way to make it do any of these things then please let the author know.

## Installing safely

Please download Fixable ONLY from the official releases page. Before running any installer please check the source, version and (where available) the Authenticode signature. DO NOT turn off any part of windows security to install or run Fixable.

## Maintainer practices

All outside contributions and release changes (workflow, actions, pins, lock files, helpers and file ops) are reviewed by maintainers.

## Access and releases

MFA is required for both GitHub and SignPath. The token is given the minimum permission needed. Release tags are protected. Each signing request for a release needs to be manually approved. Once published (immutable) the release is never overwritten.

## Updating the signing key

The RSA private key used for updates is kept out of the repo and CI and backed up properly. This key that is pinned by the client is not changed silently.

## If something is compromised

If a key, the repo or a signing account is compromised the maintainers will:

stop publishing.
notify the users and SignPath.
revoke the keys.
coordinate a secure fix.