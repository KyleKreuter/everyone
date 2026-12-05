# Security policy

## Supported versions

Only the latest released version of everyone receives security fixes.

## Reporting a vulnerability

Do not open a public issue for a security problem.

Report it through GitHub's private vulnerability reporting:

1. Open <https://github.com/KyleKreuter/everyone/security/advisories/new>.
2. Describe the problem, the affected version and the steps to reproduce it.
3. Attach a minimal input file if the problem depends on one.

You receive a first answer within 7 days. When the problem is confirmed, a fix and an
advisory are published together, and you are credited unless you ask not to be.

## Scope

everyone reads image files and mapping files supplied by the user and starts the
`ffmpeg` binary. Problems in these areas are in scope, for example a crafted mapping
file that causes a crash or excessive memory use. Problems in ffmpeg itself or in GPU
drivers belong to those projects.
