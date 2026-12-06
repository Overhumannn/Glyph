# Glyph feature matrix

This matrix records the December 6, 2026 checks. **Verified** means the scenario was exercised. **Partial** means the described subset is available. **Unverified** means an implementation exists and the full scenario remains untested. **Missing** means the feature is unavailable. Rows may combine related operations with the same status.

The tab, suggestion, and version checks use the user workflows described in Google's documentation. [Document tabs](https://support.google.com/docs/answer/15499791?hl=en) · [Suggestions](https://support.google.com/docs/answer/6033474?hl=en) · [Version history](https://support.google.com/docs/answer/190843?hl=en)

| Feature | Desktop | Web | Check and scope | Priority |
| --- | --- | --- | --- | --- |
| Open, edit, save, and reopen Glyph | Verified | Verified | Storage and tab tests include transferring files between clients. | P0 |
| DOCX text, styles, sizes, and Word export | Verified | Verified | Interoperability and round-trip tests cover supported body elements. | P0 |
| DOCX tables, grids, and merged cells | Partial | Partial | Word package checks, browser tests, and LibreOffice render comparison. Cell text appears in paragraph order and compatible edits keep the original grid and merges. | P0 |
| DOCX page text, notes, and revision markup | Partial | Partial | Package comparisons cover original parts and relationships. Single-line page text in one section is editable. Other fields, sections, and revisions stay in the source package. | P1 |
| Word 97–2003 DOC | Partial | Partial | Interoperability checks cover text extraction from ANSI and Unicode piece tables. DOC is read-only. | P0 |
| Original PDF pages, zoom, and navigation | Verified | Partial | Hayro pixel checks and Windows UI tests. Browser display uses the built-in viewer and its full visual matrix remains open. | P0 |
| PDF text copy and return to original | Verified | Verified | Multipage PDF tests cover available text and page order. | P0 |
| PDF export and system printing | Partial | Partial | Desktop PDF re-import and browser print checks. Physical printing remains open. | P0 |
| Autosave and crash recovery during long editing | Partial | Partial | Windows termination and browser failure-regression tests. Desktop has two checkpoints and web has IndexedDB and localStorage. Extended runs and sudden power loss remain open. | P0 |
| UTF-8 TXT import and export | Verified | Verified | Storage and browser tab and library scenarios check plain text. | P0 |
| ODT, RTF, Markdown, HTML, and EPUB | Missing | Missing | These formats have no dedicated codecs. | P2 |
| Format detection, file pickers, and opening from the OS | Partial | Partial | Dispatch checks extension and container. Windows accepts a command-line path. File associations and drag-and-drop remain unverified. | P2 |
| Create, rename, nest, and switch tabs | Verified | Verified | Save and reopen checks cover IDs, hierarchy, active tab, contents, and per-tab edit history. | P2 |
| Fold tabs, search their names, and search content | Verified | Verified | Filter and jump scenarios cover sibling order. | P2 |
| Delete, duplicate, sort, and move tabs | Missing | Missing | Includes changing parents and drag-and-drop. | P2 |
| Tab links, custom icons, and tabs spanning multiple documents | Missing | Missing | Tabs belong to one document and use a shared icon. | P2 |
| Heading outline, navigation, highlight, and folding | Partial | Partial | Title and H1–H3 are available. A full H1–H6 model and outline-state persistence remain open. | P2 |
| Unicode, graphemes, caret, selection, and undo | Partial | Partial | Transaction and UI checks cover basic operations. Bidirectional input and platform IME coverage remain open. | P0 |
| Text search and replace in one tab or all tabs | Verified | Verified | Storage and browser tests verify literal matching and navigation between tabs. Regular expression search is unavailable. | P2 |
| Clipboard, arbitrary rich paste, and dragging text | Partial | Partial | Basic paste handles text. Interoperable HTML or RTF clipboard behavior remains unverified. | P2 |
| Font styles, face, size, color, highlight, alignment, lists, spacing, and indent | Partial | Partial | Runs, undo, and export have tests. Full cross-engine coverage for each control remains open. | P2 |
| Copy and clear formatting, zoom, command palette, and word count | Unverified | Unverified | Commands exist. Keyboard, selection, and narrow-screen checks are pending. | P2 |
| Custom named styles, paragraph borders, letter spacing, superscript, and subscript | Missing | Missing | Standard paragraph and run options cover a smaller subset. | P2 |
| Pages, imported margins, page breaks, and scrolling | Partial | Partial | Interoperability, pagination, and scrollbar checks. A complete section editor with independent margins, numbering, and page text remains open. | P2 |
| Full pageless layout, vertical ruler, and orientation controls | Missing | Missing | The editor already has a horizontal ruler and dimensions from imported paper sizes. | P2 |
| Images, size and alt text, links, and local comments | Partial | Partial | Interoperability tests cover basic options. Text wrap, crop, rotation, captions, and positioning are future work. | P2 |
| Table editing, row and column insertion, merges, repeated headers, and page splitting | Partial | Partial | Test creates a 2 × 3 table, edits a cell, saves Glyph, and reopens DOCX. The layout panel covers rectangular creation and simple cell text. | v0.1.0 |
| Shapes, drawings, equations, contents fields, bookmarks, date fields, and smart chips | Missing | Missing | Checklists are paragraph attributes. | P3 |
| Comment threads, suggestions, change review, comparison, and version history | Missing | Missing | Local notes and undo cover individual editing sessions. | P3 |
| Spelling, dictionaries, and grammar | Partial | Partial | Windows uses its system dictionary and web uses browser spellcheck. Language coverage and grammar are unverified. | P3 |
| Translation, dictation, mail merge, publishing, and extensions | Missing | Missing | Local text snippet import is available. | P3 |
| Library, recents, favorites, search, and context actions | Partial | Verified | Index checks and UI tests cover the library, grid/list state, and images. Some Windows commands depend on other system apps. | P2 |
| Trash restore and sharing a file copy | Partial | Partial | Browser checks restore and attach a file with a test recipient. Windows uses system trash and share actions. | P2 |
| Shared folders, ownership, templates, and team activity | Missing | Missing | Glyph has a local library. | P3 |
| Live editing, presence, cursors, offline merge, roles, and link access | Missing | Missing | A standalone Yrs experiment is separate from the editor. | P3 |
| Original PDF printing, search, thumbnails, and selection | Partial | Partial | The desktop viewer has page navigation. Web relies on browser PDF controls. Original-page tools differ between clients. | P2 |
| PDF annotations, forms, OCR, and password entry | Missing | Partial | Browser viewers can supply some PDF controls. Glyph has no shared form, annotation, or OCR editor. | P3 |
| Five themes and narrow windows | Partial | Partial | Themes persist. One small web viewport was checked. Full DPI and contrast coverage remains open. | P2 |
| Keyboard access and screen readers | Partial | Partial | Keyboard shortcuts and web ARIA roles are available. Complete screen-reader and keyboard coverage remains open. | P2 |
| Rust, WebAssembly, and offline operation | Verified | Partial | Desktop uses Rust. Web shares codecs and document operations while JavaScript handles DOM editing state and undo. | P1 |

[Test report](../engineering/test-report.md) · [File formats](file-formats.md)
