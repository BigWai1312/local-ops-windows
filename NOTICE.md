# Notice

## Upstream

This project is a Windows-only derivative of:

- Project: `local-ops`
- Upstream repository: <https://github.com/laogou717/local-ops>
- Upstream license: MIT

The upstream copyright and license notices are retained. This derivative does not claim authorship of all upstream code.

## Derivative Changes

The Windows derivative includes product renaming, Windows process and port discovery, Windows launchers, Windows lifecycle hardening, Windows tests, CI/release changes, documentation updates, and privacy scanning.

Implementation ideas and code were reviewed from upstream PR #2, PR #3, and PR #4. Their respective contributors remain credited through the upstream pull-request history.

## Privacy

No local configuration, runtime logs, credentials, private commands, personal paths, or machine-specific data are intended to be included in source or release archives.


## Local Ops Lite

The Rust client uses the Windows derivative's project icon and Simplified Chinese installer strings. It includes an original Win32 interface and a process supervisor based on Windows Job Objects. The Windows layout was developed using a Stitch design reference. The release packages include Rust standard library notices and the licenses of the crates resolved in rust/Cargo.lock. The screenshot shows sample records only.
