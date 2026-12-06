# Third-party components

[Workspace SBOM](docs/dependencies/SBOM.cdx.json) · [License texts](docs/dependencies/THIRD-PARTY-NOTICES.txt) · [Original MPL source archives](docs/dependencies/MPL-SOURCES.zip)

Release packaging generates a CycloneDX 1.6 SBOM for each target. It records exact versions, package relationships, build dependencies, SPDX expressions, checksums, and Cargo source archive links. License and attribution texts are bundled as `THIRD-PARTY-NOTICES.txt`. The GPUI attribution also appears in the repository root. [Inventory generator](tools/dependency_inventory.py) · [NOTICE](NOTICE)

Glyph uses unmodified crates.io archives. Three dependencies in the Cargo graph carry an MPL-2.0 license. The packager bundles the original archives that apply to the target in `MPL-SOURCES.zip` and checks their SHA-256 hashes against `Cargo.lock`. Recipients can also get the sources from links in the SBOM and notices. MPL-2.0 continues to apply to the relevant files. [MPL distribution guidance](https://www.mozilla.org/en-US/MPL/2.0/FAQ/#q8-i-want-to-distribute-outside-my-organization-executable-programs-or-libraries-that-i-have-compiled-from-someone-elses-unchanged-mpl-licensed-source-code-either-standalone-or-part-of-a-larger-work-what-do-i-have-to-do)

| Component | Dependency path | Source |
| --- | --- | --- |
| cbindgen 0.28.0 | Via GPUI on applicable build targets | [Archive](https://static.crates.io/crates/cbindgen/cbindgen-0.28.0.crate) |
| dwrote 0.11.5 | Via zed-font-kit for DirectWrite on Windows | [Archive](https://static.crates.io/crates/dwrote/dwrote-0.11.5.crate) |
| option-ext 0.2.0 | Via dirs-sys for platform user-directory discovery | [Archive](https://static.crates.io/crates/option-ext/option-ext-0.2.0.crate) |

License exceptions apply to these exact names and versions. Changes require a new review. [License policy](deny.toml)
