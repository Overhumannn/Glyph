<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/branding/glyph-readme-dark.png">
    <img src="assets/branding/glyph-readme-light.png" width="216" height="216" alt="Glyph logo">
  </picture>
</p>
<h1 align="center">Glyph</h1>
<p align="center"><strong>Documents at native speed.</strong></p>
<p align="center">
  A fast, open-source, local-first document editor built with Rust.<br>
  Native performance, offline editing, and full ownership of your documents.
</p>
<p align="center">
  <a href="https://overhumannn.github.io/Glyph/"><strong>Try Glyph in your browser</strong></a> ·
  <a href="#get-glyph">Download v0.1.0</a> ·
  <a href="#measured-performance">Benchmarks</a>
</p>
<p align="center"><a href="LICENSE">Apache 2.0</a> · <a href="https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0">First public release</a></p>

## Get Glyph

| Platform | Get started |
| --- | --- |
| **Windows x64** | Run the installer and open Glyph from Start. [Installer](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64-setup.exe) · [Portable ZIP](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64.zip) |
| **Ubuntu 24.04 x86-64** | Install the DEB or use the AppImage on a compatible system. [DEB](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-linux-amd64.deb) · [AppImage](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-linux-x86_64.AppImage) |
| **Offline browser** | Extract the ZIP and open `Glyph.html` in Chrome, Edge, or Firefox. [Web ZIP](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-web.zip) |

Windows packages are unsigned. [Installation guide](docs/getting-started/installation.md) · [Release checksums](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/SHA256SUMS.txt)

<p align="center"><img src="assets/demos/glyph.gif" width="960" alt="Glyph edits and exports a synthetic Word document, searches nested tabs, updates a table, and views a PDF"></p>

## Working in Glyph

Glyph is an early alternative to traditional document editors for everything from quick notes to long documents.

- **Write and organize.** Format text, split a document into nested tabs, jump to headings, and search across sections.
- **Work with Microsoft Word.** Open and edit `.docx` and export supported changes back to Word. Compatible edits retain the original Word package. Older `.doc` files can be imported as text.
- **Read and reuse PDFs.** View the original pages or make an editable copy from the text layer when one is available.
- **Keep editable copies.** Save formatted text, images, and nested tabs in `.glyph`. Open and export plain UTF-8 text.

[User guide](docs/getting-started/user-guide.md) · [File format compatibility](docs/compatibility/file-formats.md) · [Known limitations](docs/compatibility/known-limitations.md)

## Local-first and offline

Opening, rendering, and editing files takes place on your device. The live editor loads from GitHub Pages and processes documents in your browser. Editing requires no account. The standalone browser download can start offline. Desktop recovery checkpoints help recover interrupted edits, and browser drafts stay in the current browser profile when storage is available.

[Saving and recovery](docs/getting-started/user-guide.md#keep-your-work) · [Security report](docs/engineering/security-report.md)

## Measured performance

| Windows benchmark | Result |
| --- | ---: |
| Warm library startup to first paint, p95 | **56.76 ms** |
| Posted character to rendered frame, p95 | **8.24 ms** |
| Open a 100-page DOCX to its first frame, median | **677 ms** |
| Render the first page of a 36-page PDF, median | **645 ms** |
| Idle editor working set | **65.31 MB** |

The figures come from fixed synthetic workloads in one Windows test environment. Warm startup begins at process creation with a warm file cache. Document-open timings also include process creation. The document times are rounded from 676.87 ms and 644.72 ms respectively. [Methodology and raw measurements](docs/engineering/performance-report.md)

## Screenshots

The library and editor below show the English interface on `main` with synthetic documents.

<p align="center">
  <a href="assets/screenshots/library-dark.png"><img src="assets/screenshots/library-dark.png" width="1200" alt="Glyph library with local Word, PDF, Glyph, and text files"></a>
</p>

<p align="center">
  <a href="assets/screenshots/editor.png"><img src="assets/screenshots/editor.png" width="1200" alt="Glyph editor with nested document tabs, a heading outline, and formatting controls"></a>
</p>

[Light library](assets/screenshots/library-light.png) · [Document outline](assets/screenshots/outline.png) · [Table editor](assets/screenshots/table.png) · [PDF viewer](assets/screenshots/pdf.png)

## Architecture

The Rust-native desktop app uses GPUI. A shared Rust engine defines the document model, validation, and file formats, with a WebAssembly build for the browser.

[Architecture guide](docs/development/architecture.md) · [Build from source](docs/development/build-from-source.md)

<details>
<summary>Project layout</summary>

~~~text
Glyph/
├── crates/
│   ├── app/          Native editor and Windows launcher
│   ├── document/     Model, tabs, and transactions
│   ├── formats/      Word and PDF adapters
│   ├── storage/      Local files and recovery
│   ├── validation/   Benchmarks and experiments
│   └── web/          WebAssembly entry point
├── web/              Browser interface and standalone build
├── tools/            Release and verification scripts
├── assets/           Branding, demo, and screenshots
├── docs/             User guides and engineering reports
└── .github/          Workflows and issue templates
~~~

</details>

[Roadmap](docs/roadmap.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Security policy](SECURITY.md)
