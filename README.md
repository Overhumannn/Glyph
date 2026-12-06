<p align="center"><img src="assets/branding/glyph-mark.png" width="88" height="88" alt="Glyph logo"></p>
<h1 align="center">Glyph</h1>
<p align="center"><strong>Documents at native speed.</strong></p>
<p align="center">A fast, open-source, local-first document editor built with Rust.</p>
<p align="center">
  <a href="https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0"><img src="https://img.shields.io/badge/release-v0.1.0-7156C9" alt="Release v0.1.0"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache_2.0-262638" alt="Apache 2.0 license"></a>
</p>

<p align="center"><img src="assets/demos/glyph.gif" width="960" alt="Glyph opens a document, edits its text, navigates nested tabs, searches, edits a table, and views a PDF"></p>

## Get Glyph

- **Windows x64.** Run the setup file and open Glyph from the Start menu. For the portable version, extract the ZIP and open `GlyphHome.exe`. [Windows installer](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64-setup.exe) · [Portable ZIP](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-windows-x64.zip)
- **Linux x86-64.** Install the DEB on Ubuntu 24.04 or run the AppImage on a compatible distribution. [Linux downloads and instructions](docs/getting-started/installation.md#linux)
- **Browser.** Extract the web ZIP, then open `Glyph.html` in Chrome, Edge, or Firefox. [Web ZIP](https://github.com/Overhumannn/Glyph/releases/download/v0.1.0/Glyph-0.1.0-web.zip)

Windows packages are unsigned. The screenshots and demo show the English interface and library on `main`. [Installation guide](docs/getting-started/installation.md)

## Working in Glyph

- Write and format text, organise it into nested tabs, and search across a document.
- Open Word files and export compatible edits while retaining the original DOCX package.
- View original PDF pages and create an editable copy of the text when a text layer is available.
- Keep work on your device, with draft recovery on desktop and offline editing in the browser.

<p align="center">
  <img src="assets/screenshots/library-dark.png" width="450" alt="Dark library with first-page previews">
  <img src="assets/screenshots/editor.png" width="450" alt="Document editor with an outline and nested tabs">
</p>

[Light library](assets/screenshots/library-light.png) · [Document outline](assets/screenshots/outline.png) · [Table editor](assets/screenshots/table.png) · [PDF viewer](assets/screenshots/pdf.png) · [User guide](docs/getting-started/user-guide.md)

## File formats

| Format | Available workflows |
| --- | --- |
| **Glyph** | Edit and save formatting, images, and nested tabs. |
| **DOCX** | Edit text and supported formatting. Add simple tables and edit plain headers and footers. Compatible Word exports preserve source layout. |
| **PDF** | View original pages or work in a separate text copy. |
| **DOC and TXT** | Import supported Word 97–2003 text. Open, edit, and export UTF-8 text. |

Glyph is in its first release series. Word page previews use Glyph's rendering of the imported layout, so complex tables and page elements may appear differently from Word. [Compatibility](docs/compatibility/file-formats.md) · [Known limitations](docs/compatibility/known-limitations.md)

## Measured performance

| Windows measurement | Result |
| --- | ---: |
| Input to rendered frame, p95 | 8.24 ms |
| Warm library launch, p95 | 56.76 ms |
| Open a 100-page DOCX, median | 677 ms |
| Render the first page of a 36-page PDF, median | 645 ms |

The figures are from one test environment with fixed workloads. [Method and raw results](docs/engineering/performance-report.md)

## Development

Glyph shares its Rust model and format adapters across GPUI desktop and WebAssembly clients. The browser distribution is a self-contained HTML file. [Architecture](docs/development/architecture.md) · [Build from source](docs/development/build-from-source.md)

[Roadmap](docs/roadmap.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [License](LICENSE)
