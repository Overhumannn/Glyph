# Security and licensing

## v0.1.1 release checks

The release workflow checks the locked dependency graph and screens the build outputs, embedded WebAssembly, source archive, installed Windows binaries, and Linux package binaries. Public web bundles have an empty local import guide. Recovery records remain in the browser profile.

## v0.1.0 assessment

The release assessment was recorded on December 6, 2026.

| Check | Result |
| --- | --- |
| Cargo audit, full lockfile | Zero known vulnerabilities at the time of the audit. RustSec contained 1,617 advisories at revision `7720381ba9643c278c87f0a39c94c5e129d1522d`. |
| Cargo deny | Licenses, sources, approved dependencies, and advisories passed. The maintenance review includes 15 specific versions. |
| Licensing | License policy permits exact MPL-2.0 versions of cbindgen, dwrote, and option-ext. The workspace inventory counts 812 packages, 389 distinct notices, and three original source archives checked against their SHA-256 hashes. |
| Distribution screening | The release scan covered source, executables, archives, offline HTML, and decoded WebAssembly. Visual regressions on private fixtures publish aggregate counts and dimensions. |

## Reviewed maintenance advisories

| Locked packages | Dependency path | Work needed for replacement |
| --- | --- | --- |
| async-std 1.13.2 and pin-utils 0.1.1 | zed-async-tar and its async stack | Migrate the upstream adapter and check file I/O. |
| instant 0.1.13 | A legacy fastrand version in the GPUI graph | Update the consumer and verify platform timers. |
| paste 1.0.15 | metal and rav1e | Coordinate changes across both consumers and verify Apple GPU and image encoding behavior. |
| proc-macro-error2 2.0.1 | stacksafe-macro | Update the build-time macro and verify compile diagnostics. |
| rustls-pemfile 2.2.0 | zed-reqwest | Adopt a version or patch with a supported PEM parser. |
| rustybuzz 0.14.1 and 0.20.1 | cosmic-text, Krilla, and usvg | Validate line breaks, fonts, metrics, and export after replacing the shaper. |
| smallstr 0.3.1 | Experimental Yrs tests | Review the development graph separately from the shipped clients. |
| ttf-parser 0.20.0, 0.21.1, and 0.25.1 | fontdb, rustybuzz, and text dependencies | Update related consumers together and verify font handling. |
| zbus_names 4.3.5, zvariant 5.15.1, and zvariant_derive 5.15.1 | Linux D-Bus and portals | Update a compatible set of zbus and portal versions and verify dialogs and serialization. |

A trial dependency resolution reported libc, mio, and memchr updates. The checked-in lockfile reproduces the reviewed graph. Cargo audit reports the maintenance warnings, and CI fails on new package, version, and advisory combinations. Cargo-deny exceptions are limited to reviewed advisory IDs. Known vulnerabilities block release checks. Replacement builds are required to measure effects on size or latency.

## Public history review

Earlier public documentation and the v0.1.0 source snapshot include benchmark hardware details. The current documentation retains the measurements and removes the machine configuration. The current screenshots and demo use synthetic documents. Cleaning the archived source and historical commits would require an owner-approved artifact and Git history change. An owner can also request cache and fork cleanup after updating the original public references.

[Maintenance review](../dependencies/maintenance-review.json) · [Cargo deny](../../deny.toml) · [Licensing](../../THIRD-PARTY.md) · [CycloneDX generator](../../tools/dependency_inventory.py) · [Distribution scanner](../../tools/check_distribution.py)
