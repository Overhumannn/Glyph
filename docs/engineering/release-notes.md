# Glyph v0.1.1 — Reliability & Data Integrity Update

Glyph is a local-first document editor built with Rust. This maintenance release supports Windows x64, Ubuntu 24.04 x86-64, and Chrome, Edge, and Firefox.

- Library actions preserve saved document text when another browser tab still shows an earlier revision.
- Conflicting edits can reopen as recovery copies. Glyph keeps a draft in memory and prompts you to download it if shared storage cannot be written safely.
- Existing v0.1.0 browser recovery records can be opened in v0.1.1.
- The Windows share test checks the selected file using normalized paths, including paths with an 8.3 name.
- The distributions use an English interface and include checksums and a dependency inventory. Documents retain Unicode support.

## Download

Use the Windows setup wizard or portable ZIP, the Ubuntu package or Linux AppImage, or open the offline `Glyph.html` included in the web ZIP. Match your download against `SHA256SUMS.txt`. [Installation](../getting-started/installation.md)

## Scope

Close editor tabs running v0.1.0 after upgrading. The original Word package retains complex structures, and Glyph stops Word export when edits are incompatible with that package. Recovery, layout, and platform limits are documented in the compatibility guide. [Known limitations](../compatibility/known-limitations.md)

[Engineering checks](release-readiness.md) · [Measured Windows performance](performance-report.md) · [License inventory and notices](../../THIRD-PARTY.md)
