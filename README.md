<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/branding/glyph-readme-dark.png">
    <img src="assets/branding/glyph-readme-light.png" width="216" height="216" alt="Glyph logo">
  </picture>
</p>
<h1 align="center">Glyph</h1>
<p align="center"><strong>Documents at native speed.</strong></p>
<p align="center">Open, edit, and export Microsoft Word (.docx) files with a fast, open-source Rust editor that works offline.</p>
<p align="center">
  <a href="https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/release-v0.1.0-7156C9" alt="Release v0.1.0"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache_2.0-262638" alt="Apache 2.0 license"></a>
</p>
<p align="center">
  <a href="#get-glyph">Download</a> · <a href="#microsoft-word-support">Word support</a> · <a href="#privacy-and-security">Privacy and security</a> · <a href="#measured-performance">Performance</a>
</p>

## Get Glyph

- **Windows x64.** Run the installer, then open **Glyph** from Start. [Download for Windows](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64-setup.exe)
- **Browser.** Extract the ZIP and open `Glyph.html` in Chrome, Edge, or Firefox. [Download for browser](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-web.zip)
- **Ubuntu 24.04 x86-64.** Install the `.deb` package and open **Glyph** from Applications. [Download for Ubuntu](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-linux-amd64.deb)

Windows packages are unsigned. The install guide includes the portable ZIP and AppImage. [Installation guide](docs/getting-started/installation.md) · [SHA-256 checksums](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/SHA256SUMS.txt)

<p align="center"><img src="assets/demos/glyph.gif" width="960" alt="Glyph opens and edits a Word document, exports it as DOCX, navigates nested tabs, searches, changes a table cell, and views a PDF"></p>

## Microsoft Word support

1. Open a `.docx` from **Open or import** on desktop or **Open a file** in the browser.
2. Edit text and supported formatting. The layout panel handles simple tables, headers, and footers.
3. Use **File → Export as Word (.docx)** on desktop or **File → Download Word (.docx)** in the browser.

Compatible edits are applied to the original Word package. Complex page elements may look different in Glyph. Older `.doc` files can be imported as text and saved to `.glyph`, `.docx`, or `.txt`. [Format compatibility](docs/compatibility/file-formats.md) · [Word round-trip tests](crates/formats/tests/word_preservation.rs)

## Privacy and security

- **Local processing.** Glyph opens, renders, and edits documents on your device. Everyday editing works offline and requires no account or upload. Sharing a copy is an explicit action.
- **Recovery.** The desktop editor writes recovery checkpoints. Browser drafts live in the current profile when local storage is available. Use **Save file** to keep a transferable `.glyph` copy. [Saving and recovery](docs/getting-started/user-guide.md#keep-your-work)
- **Checked builds.** CI checks pinned dependencies against RustSec advisories and the project's license policy. Release downloads have SHA-256 checksums. [Security report](docs/engineering/security-report.md) · [Release checksums](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/SHA256SUMS.txt)

## Measured performance

| Windows measurement | Result |
| --- | ---: |
| Input to rendered frame, p95 | **8.24 ms** |
| Warm library launch, p95 | **56.76 ms** |

The results come from one Windows test environment with fixed workloads. Input is timed from a posted character to the frame that shows it. Warm launch is timed from process creation to the library's first paint with a warm file cache. [Method and raw results](docs/engineering/performance-report.md)


## Working in Glyph

- **Find a file.** Search the library by title, star frequently used documents, or switch to a compact list. Open a card’s context menu to see the file actions available on your platform.
- **Organise a long document.** Add nested tabs for chapters or notes and collapse sections you do not need. Jump to a heading from the outline or use **Ctrl+F** to search the current tab or the whole document.
- **Write and format.** Change headings, fonts, spacing, and lists from the toolbar. Use the layout panel to add a simple table, edit a cell, or change a plain header or footer.
- **Read a PDF.** View the original pages or create a separate editable text copy when a text layer is available.

The library and editor offer System, Light, Dark, Sepia, and Cyberpunk appearances. [User guide](docs/getting-started/user-guide.md)

## Screenshots

The screenshots and walkthrough show Glyph on `main`.

### Document library

PDF cards show the first page of the original. Word and Glyph cards show the layout available to the editor.

<p align="center">
  <a href="assets/screenshots/library-dark.png"><img src="assets/screenshots/library-dark.png" width="1200" alt="Glyph library in dark mode showing first-page previews for Word, PDF, and Glyph documents"></a>
</p>

[Light library](assets/screenshots/library-light.png)

### Document editor

The editor puts the formatting toolbar above the page and keeps the tab tree and outline beside it.

<p align="center">
  <a href="assets/screenshots/editor.png"><img src="assets/screenshots/editor.png" width="1200" alt="Glyph editor showing the formatting toolbar and the outline for a document with nested tabs"></a>
</p>

[Document outline](assets/screenshots/outline.png) · [Table editor](assets/screenshots/table.png) · [PDF viewer](assets/screenshots/pdf.png)

## File formats

| Format | Available workflows |
| --- | --- |
| **Glyph** | Edit and save formatting, images, and nested tabs. |
| **DOCX** | Edit text and supported formatting. Add simple tables and edit plain headers and footers. Compatible Word exports preserve source layout. |
| **PDF** | View original pages. Extract a separate editable copy when a text layer is available. |
| **DOC** | Import text from supported Word 97–2003 files and save to a supported output format. |
| **TXT** | Open, edit, and export UTF-8 plain text. |

Word export stops when an edit cannot be safely applied to the original package. Save a `.glyph` copy to keep your edits, tabs, and the source package together. [Known limitations](docs/compatibility/known-limitations.md)

## Architecture

Glyph uses GPUI for desktop editing and a WebAssembly worker for browser-side document operations. The Rust crates share the document model, validation, and file format code. The browser UI uses the DOM for input and selection. [Architecture guide](docs/development/architecture.md)

## Project layout

~~~text
Glyph/
├── crates/                  Rust workspace
│   ├── app/                 Desktop editor and Windows launcher
│   ├── document/            Document model, tabs, and transactions
│   ├── formats/             Word and PDF adapters
│   ├── storage/             File storage and recovery
│   ├── validation/          Benchmarks and experiments
│   └── web/                 WebAssembly bindings and operations
├── web/                     Browser UI and offline HTML build
├── tools/                   Regression checks and packaging scripts
├── assets/
│   ├── branding/            Glyph logo and mark
│   ├── demos/               Product walkthrough
│   └── screenshots/         Library, editor, tables, and PDF
├── docs/
│   ├── getting-started/     Installation and user guide
│   ├── compatibility/       File formats and known limitations
│   ├── development/         Architecture, schema, and source builds
│   ├── engineering/         Test reports, benchmarks, and release checks
│   └── dependencies/        Software bill of materials and notices
├── .github/                 CI workflows and issue templates
└── Cargo.toml               Workspace manifest
~~~

## Build from source

Install Rust 1.96 and the prerequisites for your platform. Run the desktop editor from the repository root. [Platform build setup](docs/development/build-from-source.md)

~~~sh
cargo run --locked --release -p glyph
~~~

To build the offline web app, install Python 3 and run the commands below. Open the resulting `dist/Glyph.html` in a supported browser.

~~~sh
rustup target add wasm32-wasip1
python web/build.py dist/Glyph.html
~~~

## Contributing

Bug reports are easiest to reproduce with your Glyph version, platform, exact steps, and a synthetic example file when relevant. [Open an issue](https://github.com/Overhumannn/Glyph/issues/new/choose) · [Contribution guide](CONTRIBUTING.md) · [Security policy](SECURITY.md)

[Roadmap](docs/roadmap.md) · [Changelog](CHANGELOG.md) · [Apache 2.0 license](LICENSE)
