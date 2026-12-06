# Glyph file schema

Glyph files are ZIP archives. Versions 1–6 store a manifest and document snapshot. Version 6 additionally stores the original Word package for source-backed documents. Native documents without a Word source continue to use the oldest version needed by their page settings and tab structure.

| Member | Contents |
| --- | --- |
| `manifest.json` | `format` is `glyph-document`. `version` is the schema number. |
| `document.json` | At least one ordered block, plus optional `page`, `tabs`, and `active_tab`. |
| `source/word.docx` | Original Word bytes in version 6. |
| `source/paragraphs.json` | Original editable paragraph IDs in projection order in version 6. |

Version 3 expresses page dimensions and margins in twentieths of a point. `format.space_before`, `space_after`, and absolute `line_height` use the same unit. Between paragraphs, the larger adjacent spacing applies.

Version 4 adds an ordered `tabs` list. Each tab has a UUID `id`, a `name` of up to 120 characters, and a `start` identifying its first paragraph. The first tab starts at the first paragraph. Each next tab starts a new range. `active_tab` records the selected tab. Earlier documents open with a single default tab.

Version 5 adds `depth`, defaulting to zero. The list is in traversal order. The first tab is at depth zero and a child's parent is its nearest preceding ancestor one level up.

Each paragraph has a nonzero unique `id`, a `kind` of `body`, `title`, or `heading1` through `heading3`, a `text` string without CR or LF, and a `runs` list. Each run contains an exclusive UTF-8 byte `end` and a `style`. Boolean marks `bold`, `italic`, `underline`, and `strike` default to false. Optional `family`, `size`, `color`, `highlight`, and `link` carry font family, half-point size, RGB values, and a URL. Runs cover all text in order and share Unicode character boundaries. Adjacent equal styles are merged. Empty text has no runs.

Optional `format` carries alignment, list style, indentation in points, size in half-points, line spacing percentage, and a page-break flag. `picture` carries a Base64 PNG or JPEG, dimensions, description, and optional display width in points. `comments` stores paragraph notes.

~~~json
{
  "blocks": [
    {
      "id": "706e2d7f-4756-42a9-bdf4-f8dc141957a3",
      "kind": "body",
      "text": "Hello",
      "runs": [{ "end": 5, "style": { "bold": true } }]
    }
  ]
}
~~~

Reading limits the manifest to 4 KiB and the model to 24 MiB, with a separate ZIP overhead allowance. Source packages have a bounded size. Extraction stays in memory. Unknown versions and invalid model invariants raise an open error. [Storage implementation](../../crates/storage/src/lib.rs)
