# Known limitations

| Area | Current limits |
| --- | --- |
| Word | The layout panel inserts rectangular tables, edits simple cells, and changes single-line default headers and footers in a single section. The original package retains fields, graphics, and multi-paragraph page text. The editor presents table cells in reading order. |
| PDF | Editing creates a separate text copy. The viewer displays the original layout. OCR and PDF graphics editing are future work. |
| Recovery | Scheduling a desktop checkpoint starts 250 ms after the first edit. The completed write depends on the storage device and the edit size. Browser recovery uses Web Locks when IndexedDB is unavailable. If safe storage is unavailable, keep the tab open and download a copy of the draft. Close tabs running v0.1.0 when upgrading. |
| Tabs | You can create, nest, rename, fold, and search tabs. Tab duplication, drag-and-drop, and direct tab links are future work. |
| Sharing | You can share a copy of the file. Simultaneous editing, suggestions, central history, and access control require a collaboration service. |
| Platforms | The release supports Windows x64, Ubuntu 24.04 x86-64, and Chrome, Edge, or Firefox. macOS, Safari, and signed builds are planned. |

[Release checks](../engineering/release-readiness.md) · [Formats](file-formats.md) · [Feature matrix](feature-matrix.md)
