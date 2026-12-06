# Format compatibility

| Format | Opening and editing | Saving and limits |
| --- | --- | --- |
| Glyph v1–v6 | Desktop and web use the same Rust codec. | Both preserve tab nesting, text, and styles. Version 6 also keeps the original Word package and paragraph map for DOCX imports. |
| Imported DOCX | The editor handles text, a subset of styles, lists, links, images, and comments. The main editor shows the contents of table cells in order. The layout panel adds tables and edits simple cells and single-line page text. | Exporting an unchanged document returns the original bytes. Supported text edits patch the original OOXML. Unsupported changes stop export before replacing the destination. Save the edited copy in Glyph to retain those changes. |
| New DOCX export | Glyph builds an OOXML package from a document created in the editor. | It maps the supported heading levels and formatting. New tab names become headings in a linear export. For imported DOCX, a custom XML part records Glyph tab names and boundaries. |
| DOC 97–2003 | Text is extracted from supported ANSI and Unicode CFB streams. | Export as Glyph, DOCX, or TXT. The original binary DOC is read-only. |
| PDF | Open the original pages in the viewer or make a separate editable text copy. | Desktop exports through Krilla and the browser uses its print workflow. Scans need a text layer for editable text. |
| UTF-8 TXT | Open and edit Unicode text. | Text export preserves text and line breaks. |

The document library uses the first original page for PDF previews and a preview of Glyph's editable layout for Word and Glyph files. Complex Word elements can appear differently from their native layout.

Word regressions cover merged cells, headers, footers, sections, a bookmark, a hyperlink, numbering, external parts, and preserving an existing destination when export stops. For a 33-page DOCX rendered in LibreOffice at 96 dpi, the only differences were 905 pixels in a 118 × 15 rectangle on page two. Differences in a separate synthetic file fit inside one line in LibreOffice and Microsoft Word. In an 11-page document with 32 images and nested tables, 10 pages matched pixel for pixel in Word. On the first page, 416 pixels changed within one line. Word counted one table and one page in both copies of the simpler synthetic fixture. [Word regressions](../../crates/formats/tests/word_preservation.rs) · [Test report](../engineering/test-report.md)
