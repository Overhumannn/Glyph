# Glyph v0.1.0

Glyph is a local-first document editor built with Rust. The first open-source release supports Windows x64, Ubuntu 24.04 x86-64, and an offline browser build for Chrome, Edge, and Firefox.

- Open and edit DOCX while retaining the original Word package. Compatible edits preserve the source tables, sections, headers, footers, and metadata.
- Open original PDF pages or make an editable text copy when a text layer is available.
- Add basic tables, edit individual cells, and change single-line default headers and footers in the layout panel.
- Organize documents with nested tabs, search and replace across the document, and choose among five appearances.
- Restore interrupted desktop drafts and reopen browser drafts from local storage.

## Download

Use the Windows setup wizard or portable ZIP, the Ubuntu package or Linux AppImage, or open the offline `Glyph.html` included in the web ZIP. Match your download against `SHA256SUMS.txt`. [Installation](../getting-started/installation.md)

## Scope

This is an early release. The original package retains complex Word structures. Glyph stops Word export when edits are incompatible with that package. The editor displays body content and offers a separate panel for tables and page text. Advanced Word layout, general PDF editing, macOS, Safari, signing, real-time collaboration, and version history are scheduled for later releases. [Known limitations](../compatibility/known-limitations.md)

[Engineering checks](release-readiness.md) · [Measured Windows performance](performance-report.md) · [License inventory and notices](../../THIRD-PARTY.md)
