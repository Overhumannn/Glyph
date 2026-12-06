# Engineering audit

The v0.1.0 scope is local editing on Windows, Ubuntu, and supported browsers. This report records fixes to Word preservation, recovery, and packaging. [Release readiness](release-readiness.md)

| Area | Fix or result |
| --- | --- |
| Word repackaging | Modify the relevant XML, copy the remaining archive parts, and verify the output by importing it again. A conflicting edit leaves the destination intact. |
| Word source in a saved Glyph file | Schema v6 keeps the OOXML package and paragraph mapping, including documents with nested tabs. |
| Tab names after Word export | Glyph writes explicit navigation to a custom XML part. On reopening, it checks the content fingerprint before restoring the tab boundaries. |
| Unsaved edits on Windows | Incremental objects, two validated checkpoints, an owner lock, and automatic draft reopening protect edits after a crash. |
| Edits during a manual save | Completion checks the editor revision and leaves newer changes queued for save. |
| IndexedDB unavailable or over quota | The browser tries a second local store and reports when edits are held only in memory. |
| Launch and file opening | File reads can begin during interface startup. PDF rendering reuses an allocated buffer. A web worker handles WebAssembly decoding. |
| Undo after replacing text with identical content | Undo restores the selection while keeping the document content and revision. The test suite covers 4,096 generated replacements and a fixed Unicode case. |
| Large web libraries | Search covers the full index. The library appends up to 48 cards at a time. |
| Packaging, licensing, and privacy | The build checks approved MPL versions, generates the SBOM and notices, includes applicable MPL source archives, remaps build paths, and scans packages and embedded WebAssembly. |

[Changelog](../../CHANGELOG.md) · [Feature matrix](../compatibility/feature-matrix.md) · [Rust architecture](../development/rust-architecture.md) · [Test report](test-report.md)
