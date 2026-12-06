# Where Glyph runs its code

| Layer | Desktop | Browser |
| --- | --- | --- |
| Data and invariants | Rust models paragraphs, runs, UUIDs, tab boundaries, selections, and transactions. | The same model validates files and document operations in WebAssembly. Live input also uses browser DOM nodes. |
| Application | Workspace coordinates local files, the library, and GPUI input. | JavaScript passes content and commands to the shared Rust engine and mounts the result. |
| Formats and storage | Rust handles files and commits recovery checkpoints to disk. | Rust codecs run in a worker. Browser persistence uses IndexedDB and a localStorage rescue copy. |
| Presentation | GPUI handles editor frames. The Windows launcher draws the library with GDI. | HTML and CSS draw the library and editor. The system PDF viewer and print UI handle full PDF viewing and printing. |
| Layout | GPUI shapes the editor. Parley and Krilla compute PDF export geometry. Hayro rasterises PDF pages. | The DOM controls text layout and page offsets. Hayro builds first-page PDF thumbnails through WebAssembly. |
| Collaboration | Yrs runs in the validation workspace. | The app ships without a collaboration server, protocol, or persistent CRDT. |

The domain depends on data structures, Unicode, serialisation, and hashing. Search uses literal Unicode matching in Rust on both clients. Browser results convert to UTF-16 DOM offsets, and both clients apply replacements through the same editor. Word layout commands share the OOXML adapter. OS input, clipboard, drawing, input history, and durable storage remain platform adapters.

[Cargo workspace](../../Cargo.toml) · [Tabs and search](../../crates/document/src/tabs.rs) · [WASM bridge](../../crates/web/src/lib.rs) · [Word layout](../../crates/formats/src/word_layout.rs)
