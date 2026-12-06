# Glyph v0.1.0

Glyph is a local-first document editor built with Rust. This first open-source release supports Windows x64, Ubuntu 24.04 x86-64, and an offline browser build for Chrome, Edge, and Firefox.

- Open and edit DOCX while retaining the original Word package. Compatible edits preserve the source tables, sections, headers, footers, and metadata.
- Open original PDF pages or make an editable text copy when a text layer is available.
- Add basic tables, edit individual cells, and change single-line default headers and footers in the layout panel.
- Organize documents with nested tabs, search and replace across the document, and choose among five appearances.
- Restore interrupted desktop drafts and reopen browser drafts from local storage.

## Download

Use the Windows setup wizard or portable ZIP, the Ubuntu package or Linux AppImage, or open the offline `Glyph.html` included in the web ZIP. Match your download against `SHA256SUMS.txt`. [Installation](../README.md#install)

## Scope

This is an early release. Complex Word layouts are preserved in the source package, and changes incompatible with that package stop Word export. Glyph displays body content in its editor and provides a separate table and page-text panel. Advanced Word layout tools, universal PDF editing, macOS, Safari, signing, real-time collaboration, and version history are outside the v0.1.0 scope. [Known limitations](../KNOWN_LIMITATIONS.md)

[Engineering checks](../RELEASE_READINESS.md) · [Measured Windows performance](../PERFORMANCE_REPORT.md) · [License inventory and notices](../THIRD-PARTY.md)
