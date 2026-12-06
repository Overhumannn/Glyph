<p align="center">
  <img src="crates/app/assets/glyph-mark.png" width="96" height="96" alt="Glyph logo">
</p>
<h1 align="center">Glyph</h1>
<p align="center"><strong>Documents at native speed.</strong></p>
<p align="center">A local-first document editor built with Rust.<br>Open Word and PDF files, write across nested tabs, and keep your work on your device.</p>
<p align="center">
  <a href="https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0"><strong>Download v0.1.0</strong></a>
  · <a href="#install">Install</a>
  · <a href="#установка">По-русски</a>
  · <a href="#file-support">File support</a>
  · <a href="LICENSE">Apache 2.0</a>
</p>

<p align="center">
  <img src="docs/media/glyph-demo.gif" alt="Glyph opens a document, switches tabs, finds text, and shows the editable table grid" width="940">
</p>

## Install

Download the package for your platform from [GitHub Releases](https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0).

| Platform | Install and open |
| --- | --- |
| **Windows x64** | Run `Glyph-0.1.0-windows-x64-setup.exe`. Open **Glyph** from the desktop or Start menu. The portable ZIP works after extraction. Start **GlyphHome.exe** in the extracted folder. |
| **Ubuntu 24.04 x86-64** | Download the `.deb`, run `sudo apt install ./Glyph-0.1.0-linux-amd64.deb`, then open **Glyph** from the applications menu. |
| **Linux AppImage** | Make the AppImage executable and open it. In a terminal, run `chmod +x Glyph-0.1.0-linux-x86_64.AppImage` and `./Glyph-0.1.0-linux-x86_64.AppImage`. |
| **Web** | Extract `Glyph-0.1.0-web.zip`. Open **Glyph.html** in Chrome, Edge, or Firefox. It runs locally and works offline. |

The release includes SHA-256 checksums and a software bill of materials (SBOM). Windows builds are unsigned. The Linux AppImage targets distributions with glibc compatibility with Ubuntu 24.04 and a working Vulkan driver.

## Установка

- **Windows.** Скачайте установщик и запустите его. Откройте Glyph с рабочего стола. В переносимом ZIP сначала распакуйте все файлы, затем откройте `GlyphHome.exe`.
- **Ubuntu 24.04.** Скачайте `.deb` и выполните `sudo apt install ./Glyph-0.1.0-linux-amd64.deb`. Glyph появится в меню приложений.
- **В браузере.** Распакуйте веб-архив и дважды нажмите `Glyph.html`. Документы открываются локально в Chrome, Edge и Firefox. [Файлы выпуска](https://github.com/Overhumannn/Glyph/releases/tag/v0.1.0)

## Work with a document

- **Organize.** Add and fold nested tabs, jump to headings, or find and replace text across the document. The library offers previews, favorites, and file actions through a right-click menu.
- **Edit.** Format text, add images and links, and use **Insert → Tables, header & footer** to add a simple table, edit a cell, or change a plain header or footer. In the web client, use **Вставка → Таблицы и колонтитулы**.
- **Keep a working copy.** Save as `.glyph` to keep tabs, formatting, and the original Word package together. Desktop Glyph restores an interrupted draft from its recovery journal. Web Glyph stores drafts in the browser and can download a portable copy.
- **Choose an appearance.** Use system, light, dark, sepia, or cyberpunk mode.

<p align="center">
  <img src="docs/media/library.png" alt="Glyph library with document previews in the dark theme" width="450">
  <img src="docs/media/editor.png" alt="Glyph editor with a document and its tabs" width="450">
</p>

[Table and page-text panel](docs/media/table.png)

## File support

| Format | What works in v0.1.0 |
| --- | --- |
| **Glyph** | Open, edit, and save documents with nested tabs, images, and formatting in either client. |
| **DOCX** | Open for editing and export compatible changes into the original Word structure. An unchanged export returns the original bytes. A change that would lose source layout blocks DOCX export. |
| **PDF** | View original pages. PDFs with a text layer can also open as an editable text copy. |
| **DOC and UTF-8 TXT** | Read supported legacy Word text and edit UTF-8 text. TXT export produces plain text. |

**Early release.** The table editor supports simple cells and rectangular tables. Headers and footers support single-line text in the default section. The main editing surface displays Word table content in reading order. Use Word export to see the full original layout. PDF editing works on a text copy. macOS, Safari, collaboration, and version history are planned for later releases. [Compatibility matrix](FORMAT_COMPATIBILITY.md) · [Known limitations](KNOWN_LIMITATIONS.md)

## Measured performance

| Windows benchmark | Result |
| --- | ---: |
| Input to rendered frame, p95 | 8.24 ms |
| Warm library launch, p95 | 56.76 ms |
| Open and display a 100-page DOCX, median | 677 ms |
| First PDF page, 36-page document, median | 645 ms |

These measurements come from one Windows system with a Xeon E5-2667 v4 and an RTX 3060 Ti. The report includes the before/after dataset, recovery timings, and stress runs. [Benchmark methods and raw results](PERFORMANCE_REPORT.md)

## Build from source

Glyph uses Rust 1.96, a shared document engine, GPUI on desktop, and WebAssembly in the standalone browser build. The browser uses its DOM for selection and input. Windows needs MSVC C++ Build Tools and the Windows SDK with `fxc.exe`. Ubuntu needs the Fontconfig, FreeType, X11/XCB, xkbcommon, Wayland, and Vulkan build dependencies listed in CI. [Architecture](RUST_ARCHITECTURE.md) · [Linux build environment](.github/workflows/checks.yml)

~~~sh
cargo run --locked --release -p glyph
rustup target add wasm32-wasip1
python web/build.py dist/Glyph.html
~~~

[Release checks](RELEASE_READINESS.md) · [Tests](TEST_REPORT.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)
