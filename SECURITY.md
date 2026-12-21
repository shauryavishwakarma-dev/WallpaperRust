# Security Policy

## Supported Versions

Security fixes are applied to the latest `2.x` release on `main`.

## Reporting a Vulnerability

If you find a security issue (for example, path traversal in archive/package extraction, unsafe IPC handling, updater integrity, or Win32 privilege issues), please **do not open a public issue**.

Report it privately using [GitHub Security Advisories](https://github.com/shauryavishwakarma-dev/EngineRust/security/advisories/new). Include steps to reproduce and the affected version so it can be verified and patched quickly.

## Release Integrity

- Official Windows installers (`.msi`) and portable archives (`.zip`) are built and uploaded directly by GitHub Actions from tagged commits on `main`.
- Every release includes a `SHA256SUMS.txt` file for verifying downloads.
- Bundled third-party `libmpv-2.dll` binaries are pinned to a specific LGPL release and verified by SHA-256 during packaging.
