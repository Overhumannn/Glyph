# Glyph architecture

The Windows shortcut starts a small Win32/GDI library. It reads a shared index, draws cards, and handles file actions. Plain-text previews use a bounded read in the launcher. Other previews run in the editor's format code through a local pipe, in batches, and are kept in memory. PDF previews render the first original page at thumbnail size. Editable paper previews reuse the print layout and stop at the first visible page. GPUI draws the library on the other desktop platforms.

The Windows launcher passes its size and position when it opens the GPUI editor. Returning to the library hides the editor window and preserves its selection, undo history, and unsaved changes. The launcher passes index changes and the current file back to the editor. Launching again activates the visible Glyph window on the same Windows desktop.

Native input applies a document transaction, updates geometry, and draws a frame. Saving snapshots the model and writes it in a background task.

## Module boundaries

| Crate | Responsibility |
| --- | --- |
| `glyph-document` | Paragraph UUIDs, kinds, rich-text runs, selection, tabs, and transactions. |
| `glyph-storage` | Glyph ZIP and UTF-8 storage, validation, atomic writes, and recovery checkpoints. |
| `glyph-formats` | Word adapters, PDF text extraction and rasterisation, native PDF layout and export. |
| `glyph-web` | Document operations and file conversion in the browser's WebAssembly worker. |
| `glyph` | GPUI editor, Windows launcher, dialogs, file operations, library, and input. |
| `glyph-validation` | Parley and Yrs experiments, verification, and benchmarks. It is outside the shipping app dependency graph. |

A position combines a paragraph UUID and a UTF-8 byte offset. Unchanged paragraphs retain their snapshot object. Splitting preserves the first paragraph UUID and creates IDs for the later pieces. The editor validates Unicode boundaries and handles ordinary movement and deletion by grapheme. Runs cover the full paragraph and the model merges adjacent runs with equal styles.

A transaction stores the affected blocks, selection, and revisions before and after an edit. Undo restores the old revision, so returning to a saved state clears the unsaved marker. IME composition can group updates into one undo step. Relating positions across collaborative revisions would require a CRDT-relative representation.

## Layout and input

The native editor uses GPUI's `WindowTextSystem::shape_text` and `WrappedLine::paint`. Its line geometry also drives hit testing, selection, and navigation. Paragraph shaping is cached by document snapshot, width, and foreground colour. An edit shapes the affected paragraph and recalculates vertical offsets. Rendering draws paragraphs visible in the scrolling area. Initial shaping and offset updates take place on the UI thread. [GPUI](https://docs.rs/gpui/0.2.2/gpui/)

`EntityInputHandler` translates platform UTF-16 ranges into model UTF-8 positions and provides caret geometry. Clipboard input uses plain text. Visual boundaries, mixed direction, and IME composition still need broader system testing. [Input handling](https://docs.rs/gpui/0.2.2/gpui/trait.EntityInputHandler.html)

Parley shapes print text and supplies line breaks, bidi runs, positioned glyphs, and cursor coordinates. Krilla writes the PDF. A shared screen and print layout would also need to agree on font instances, face indices, variations, fallback, and glyph identities. Family names alone cannot map Parley glyphs back to GPUI font IDs. Incremental pagination could reuse previous pages and stop recalculating once an unchanged boundary is reached. [Parley](https://docs.rs/parley/0.14.0/parley/) · [Krilla](https://docs.rs/krilla/0.8.2/krilla/)

## Library and storage

The desktop index stores paths, opening times, favourites, list mode, snippets, and appearance. Opening moves the file to the front. Preview failures leave an actionable file card. The index writer serialises snapshots and flushes the final snapshot on normal shutdown. Browser cards render the imported text model, and PDF thumbnails are generated in the worker for cards near the viewport. The browser stores documents in IndexedDB.

A `.glyph` file is a ZIP archive containing versioned JSON and, when present, the source Word package. Saving syncs a temporary file in the destination directory and replaces the target. Recovery uses a separate journal with versioned checksums. [File schema](file-schema.md) · [Persistence checks](../engineering/test-report.md)

## Technology notes

| Component | Result |
| --- | --- |
| GPUI 0.2.2, Apache-2.0 | Native rendering, input, and platform-dialog interfaces. [Source](https://github.com/zed-industries/zed/tree/main/crates/gpui) |
| Parley 0.14.0, Apache-2.0 or MIT | Run styling, wrapping, bidi, and hit testing. [API](https://docs.rs/parley/0.14.0/parley/) |
| Yrs 0.28.2, MIT | Two off-line clients converged on text and attributes after exchanging updates. Sticky indices retained their anchors. Local undo preserved the other client's edit. This experiment covers one nested UUID and has yet to validate block ordering, moves, parent deletion, or recovery. [Source](https://github.com/y-crdt/y-crdt) |
| ZIP 9.9.0 and Serde 1.x | The Glyph container and JSON snapshots. Tests cover replacement, decoding, and error paths. [ZIP](https://docs.rs/zip/9.9.0/zip/) · [Serde](https://serde.rs/) |
| ZIP and roxmltree 0.21 | Original Word package and surgical OOXML updates. [Adapter](../../crates/formats/src/word.rs) |
| Krilla 0.8.2 and Hayro | PDF generation, original page rasterisation, and thumbnails. [Krilla](https://github.com/LaurenzV/krilla) |
| Tokio, Axum, and Rusqlite | Candidates for networking or indexing if the project adds those services. [Tokio](https://tokio.rs/) · [Axum](https://github.com/tokio-rs/axum) · [Rusqlite](https://github.com/rusqlite/rusqlite) |

Earlier Linux WSLg trials hit an `UnsupportedVersion` Wayland negotiation error. XWayland was usable after starting with `env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET cargo run --locked -p glyph`. The lockfile pins libc 0.2.186 and mio 1.2.3 for compatibility with GPUI 0.2.2 and transitive xattr 0.2.3, which refers to `ENOATTR`. [Release verification](../engineering/test-report.md)
