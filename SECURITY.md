# Security policy

sastrakit handles student portal passwords and session cookies, so we take
reports seriously.

## Reporting a vulnerability

Report it privately through GitHub:
[**Report a vulnerability**](https://github.com/Opennet-sastra/sastrakit/security/advisories/new).
Please do not open a public issue.

Useful things to include: the affected crate and version, what an attacker
could do, and steps to reproduce. Never include real credentials or personal
data in a report.

We aim to acknowledge reports within 48 hours and to coordinate a fix and a
disclosure date with you.

## In scope

- Credential or session leaks (logs, `Debug` output, the database, memory).
- Weaknesses in `sastrakit-vault` encryption or key handling.
- TLS or host-pinning bypasses.
- Requests sent anywhere other than SASTRA's own servers.

Vulnerabilities in SASTRA's portal itself are out of scope: report those to
the university.

## Supported versions

Only the latest release receives security fixes.
