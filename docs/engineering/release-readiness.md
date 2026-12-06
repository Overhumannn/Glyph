# Glyph release checks

## v0.1.1 acceptance

Use the Release candidates run for the commit that supplies the published files. The workflow runs Windows and Ubuntu native checks, Chrome, Edge, and Firefox browser suites, dependency and license verification, and packaging and installation checks. It builds the source archive and workspace SBOM from the same commit. The release checksum file covers all published package files and the SBOM.

The recovery regression checks that metadata changes leave document text intact, stale edits survive as copies, and a deleted entry stays deleted. [Release candidates](https://github.com/Overhumannn/Glyph/actions/workflows/candidates.yml) · [Recovery regression](../../tools/test_web_recovery.cjs)

## v0.1.0 evidence

The first open-source release supports local work on Windows x64, Ubuntu 24.04 x86-64, and Chrome, Edge, and Firefox.

| Release criterion | Results and boundaries |
| --- | --- |
| Persistence and recovery | Windows reopens a draft after process termination. Under Linux ENOSPC the preceding revision remained readable, and the next save succeeded after space was restored. Browser tests cover reload, blocked IndexedDB, quota failures, and tab close. |
| DOCX and basic layout | A real Word file retained 32 of 33 pages pixel for pixel after a supported edit. The remaining difference stayed on the edited line. Regressions cover OOXML parts, relationships, grids, hyperlinks, sections, and page text. Glyph and Microsoft Word reopened a new DOCX with a table, header, and footer created in Glyph. |
| PDF | Tests cover text, a scan image, blank pages, navigation, and export. The browser's PDF viewer displays the original in the web client. |
| Shared Rust core | Rust components handle formats, validation, literal Unicode search, text replacement, tables, and header and footer operations. Desktop uses GPUI. Browser input and selection use the DOM. |
| Dependencies | The release audit reported zero known RustSec vulnerabilities. Fifteen specific maintenance warnings were reviewed. New warnings and known vulnerabilities fail the checks. Packages include notices, an SBOM, and applicable MPL sources. |
| Build and delivery | GitHub Actions builds Windows, Linux, Web, and the source archive and checks installation, privacy, and checksums. Two browser builds made in one CI environment must produce identical bytes. |

Later releases cover macOS, Safari, signing, collaboration, extended version history, and further optimisation.

[Packaging workflow](https://github.com/Overhumannn/Glyph/actions/workflows/candidates.yml) · [Test report](test-report.md) · [Formats](../compatibility/file-formats.md) · [Known limitations](../compatibility/known-limitations.md) · [Security](security-report.md) · [Performance](performance-report.md)
