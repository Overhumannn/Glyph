# Glyph test report

## v0.1.1 reliability checks

The browser recovery suite exercises blocked or quota-limited IndexedDB, two tabs editing the same draft with a stale view of browser storage, metadata updates from stale cards, trash and deletion, unavailable locks, local storage write failures, and v0.1.0 migration through a browser restart. It also verifies that an unsaved in-memory revision remains downloadable. Windows checks the selected share attachment using normalized paths.

The release candidate workflow records Windows, Ubuntu, Chrome, Edge, and Firefox results for the commit packaged in each run. [Browser recovery regression](../../tools/test_web_recovery.cjs) · [Release candidates](https://github.com/Overhumannn/Glyph/actions/workflows/candidates.yml)

## v0.1.0 evidence

These results document the December 6, 2026 release checks.

| Environment | Check | Result and boundary |
| --- | --- | --- |
| Windows x64 | Rust release unit and integration tests, rustfmt, Clippy with all targets and features, and generated docs | Forty-six tests and the tooling checks passed. Process checks used a separate Win32 desktop. |
| Windows recovery | Type, wait for a durable checkpoint, terminate the real process, reopen, and type again | The draft reopened with the recovered edit, and both edits persisted. The source file stayed intact. Four TerminateProcess runs reached the first checkpoint in 295, 294, 283, and 271 ms. One measurement under parallel load took 601 ms. The short-edit test allows one second. |
| Storage | Session ownership, incremental objects, corrupt checkpoint, and filesystem errors | The earlier valid transaction remained readable. Linux returned ENOSPC for a manual save and a checkpoint on a full tmpfs. Both earlier versions reopened and another save succeeded after space became available. |
| Linux x86-64, WSL Ubuntu | Native build, applicable tests, and a synthetic document opened on an isolated Xvfb | Forty-four tests passed. The application opened the file and recorded it in a private test library. Dialogs and IME need further checks. |
| Edge, Chrome, and Firefox | Offline HTML, WASM search and replace, tabs, the library, Word, tables, page text, and IndexedDB and quota failures | Scenarios included DOCX reopening, 2,000 stored documents, 300 tabs, 100 edits, and 20 reopenings. |
| Word and PDF | OOXML part preservation, reopening, safe refusal, Word edits, and full PDF comparison from LibreOffice | Of 33 original Word pages in LibreOffice, 32 matched pixel for pixel after a supported edit. Only the edited line changed on the other page. Public evidence gives aggregate results for private fixtures. |
| Microsoft Word 16.0.19127 on Windows | Open a synthetic DOCX and the edited copy in a separate process on a private desktop and export both to PDF | Both had one table and one page. At 96 dpi, 477 pixels changed within one line. |
| Transactions and undo | 4,096 generated replacement cycles and a case with identical Unicode text | Undo restored selection and the corresponding revision. The grouped edit remained one history step. |
| Generated parser checks | 384 reproducible combinations of paragraphs, Unicode, formatting, ZIP compression, and truncation | Complete files round-tripped through DOCX, Glyph, and DOCX again. Truncated inputs were rejected. Longer, instrumented runs would quantify coverage. |
| Basic layout | Windows creates a table and updates header or footer text, with both operations recovered from the journal. Web checks a 2 × 3 table, cell editing, both page texts, undo, redo, and export. | Microsoft Word displayed the cells, header, and footer in the exported file. |
| PDF in the browser | View and download the original, extract a text copy, and return to the original | The downloaded bytes matched the input. Navigation between the original and extracted text passed. |
| Local package checks | Windows installer, portable ZIP, offline web package, and checksums | Rebuilding the web package from the source archive in the same environment produced a matching SHA-256. Clean installation and hosted packages have a separate CI workflow. |

Remaining checks include power loss during a write, slow physical disks, long-running memory tests, physical 120 Hz output, physical printers, dialogs, and complete device input coverage. If both browser stores fail, Glyph reports that the user needs to download a copy to keep their draft.

[Release evidence](data/release-evidence.json) · [Word tests](../../crates/formats/tests/word_preservation.rs) · [Generated format checks](../../crates/formats/tests/format_properties.rs) · [Windows recovery test](../../tools/test_crash_windows.py) · [Word rendering test](../../tools/verify_word_windows.py) · [Disk-full test](../../tools/test_low_space_linux.sh) · [CI checks](../../.github/workflows/checks.yml)
