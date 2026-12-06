use std::{
    collections::HashMap,
    fs::{File, create_dir_all},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

use glyph_document::{Document, Kind};
use serde::{Deserialize, Serialize};

use crate::theme::Appearance;

const MAX_RECENT: usize = 60;
const MAX_METADATA_BYTES: u64 = 512 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Section {
    #[default]
    Home,
    Recent,
    Documents,
    Favorites,
}

impl Section {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Recent => "Recent",
            Self::Documents => "Documents",
            Self::Favorites => "Favorites",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Home => "Your workspace",
            Self::Recent => "Recent documents",
            Self::Documents => "Documents",
            Self::Favorites => "Favorites",
        }
    }

    pub(crate) fn list_label(self) -> &'static str {
        match self {
            Self::Home | Self::Recent => "Recently opened",
            Self::Documents => "Saved documents",
            Self::Favorites => "Starred documents",
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Entry {
    pub(crate) path: PathBuf,
    pub(crate) opened: u64,
    pub(crate) starred: bool,
}

impl Entry {
    pub(crate) fn title(&self) -> String {
        self.path.file_stem().map_or_else(
            || "Untitled".into(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub(crate) fn format_label(&self) -> String {
        self.path
            .extension()
            .and_then(|ext| ext.to_str())
            .map_or_else(|| "Document".into(), str::to_uppercase)
    }

    pub(crate) fn opened_label(&self) -> String {
        let age = now().saturating_sub(self.opened);
        match age {
            0..=59 => "Just now".into(),
            60..=3599 => format!("{} min ago", age / 60),
            3600..=86399 => format!("{} hr ago", age / 3600),
            86400..=172799 => "1 day ago".into(),
            _ => format!("{} days ago", age / 86400),
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct LibraryData {
    pub(crate) appearance: Appearance,
    pub(crate) list_view: bool,
    entries: Vec<Entry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) snippets: Vec<Snippet>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Snippet {
    pub(crate) name: String,
    pub(crate) text: String,
}

impl LibraryData {
    pub(crate) fn add_snippets(&mut self, items: Vec<Snippet>) -> Result<(), &'static str> {
        if items.is_empty() || items.len() + self.snippets.len() > 32 {
            return Err("use between 1 and 32 snippets in total");
        }
        let mut names = self
            .snippets
            .iter()
            .map(|s| s.name.as_str())
            .collect::<std::collections::HashSet<_>>();
        for item in &items {
            if item.name.trim().is_empty()
                || item.name.len() > 120
                || item.text.trim().is_empty()
                || item.text.len() > 2048
            {
                return Err("use a name up to 120 bytes and text up to 2 KiB");
            }
            if !names.insert(item.name.as_str()) {
                return Err("choose a unique name for each snippet");
            }
        }
        self.snippets.extend(items);
        Ok(())
    }

    pub(crate) fn entries(&self, section: Section, query: &str) -> Vec<&Entry> {
        let query = query.trim().to_lowercase();
        let limit = if section == Section::Home && query.is_empty() {
            6
        } else {
            MAX_RECENT
        };
        let mut entries = self
            .entries
            .iter()
            .filter(|entry| section != Section::Favorites || entry.starred)
            .filter(|entry| query.is_empty() || entry.title().to_lowercase().contains(&query))
            .take(limit)
            .collect::<Vec<_>>();
        if section == Section::Documents {
            entries.sort_by_cached_key(|entry| entry.title().to_lowercase());
        }
        entries
    }

    fn record(&mut self, path: PathBuf, opened: u64) {
        let previous = self.entries.iter().position(|entry| entry.path == path);
        let starred = previous
            .map(|index| self.entries.remove(index).starred)
            .unwrap_or(false);
        self.entries.insert(
            0,
            Entry {
                path,
                opened,
                starred,
            },
        );
        if self.entries.len() > MAX_RECENT {
            let index = self
                .entries
                .iter()
                .rposition(|entry| !entry.starred)
                .filter(|&index| index > 0)
                .unwrap_or(MAX_RECENT);
            self.entries.remove(index);
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Preview {
    pub(crate) title: String,
    pub(crate) paragraphs: Vec<String>,
}

impl Preview {
    pub(crate) fn excerpt_line(&self) -> Option<&str> {
        self.paragraphs
            .iter()
            .filter(|line| !line.starts_with("PDF ·"))
            .max_by_key(|line| line.len())
            .map(String::as_str)
    }

    pub(crate) fn text_file(path: &Path) -> Option<Self> {
        let mut prefix = Vec::new();
        File::open(path)
            .ok()?
            .take(64 * 1024)
            .read_to_end(&mut prefix)
            .ok()?;
        let text = String::from_utf8_lossy(&prefix);
        let paragraphs = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|s| !s.trim().is_empty())
            .take(4)
            .map(|s| excerpt(s, 180))
            .collect();
        Some(Self {
            title: String::new(),
            paragraphs,
        })
    }
    pub(crate) fn read_path(path: &Path) -> Option<Self> {
        if let Some(extension) = path.extension().and_then(|s| s.to_str()) {
            if extension.eq_ignore_ascii_case("pdf") {
                let (count, doc) = glyph_formats::Pdf::preview(path).ok()?;
                let mut paragraphs = vec![format!(
                    "PDF · {count} {}",
                    if count == 1 { "page" } else { "pages" }
                )];
                if let Some(doc) = doc {
                    paragraphs.extend(
                        doc.blocks()
                            .iter()
                            .filter(|b| !b.text().trim().is_empty())
                            .take(3)
                            .map(|b| excerpt(b.text(), 150)),
                    );
                }
                return Some(Self {
                    title: path.file_stem()?.to_string_lossy().into_owned(),
                    paragraphs,
                });
            }
            if extension.eq_ignore_ascii_case("txt") {
                return Self::text_file(path);
            }
        }
        let (document, _) = glyph_formats::open_editable(path).ok()?;
        Some(Self::from_document(&document))
    }
    pub(crate) fn from_document(document: &Document) -> Self {
        let mut blocks = document
            .blocks()
            .iter()
            .filter(|block| !block.text().trim().is_empty());
        let title = if blocks
            .clone()
            .next()
            .is_some_and(|b| b.kind() != Kind::Body)
        {
            blocks
                .next()
                .map(|block| excerpt(block.text(), 62))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let paragraphs = blocks
            .take(4)
            .map(|block| excerpt(block.text(), 180))
            .collect();
        Self { title, paragraphs }
    }
}

fn excerpt(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let mut excerpt = chars.by_ref().take(max).collect::<String>();
    if chars.next().is_some() {
        excerpt.push('…');
    }
    excerpt
}

#[derive(Clone)]
pub(crate) struct Library {
    pub(crate) data: LibraryData,
    pub(crate) previews: HashMap<PathBuf, Option<Preview>>,
    writer: Option<mpsc::Sender<Option<LibraryData>>>,
    error: Arc<Mutex<Option<String>>>,
}

impl Library {
    #[cfg(windows)]
    pub(crate) fn preview_snapshot(&self) -> Self {
        Self {
            data: self.data.clone(),
            previews: self.previews.clone(),
            writer: None,
            error: self.error.clone(),
        }
    }
    pub(crate) fn open() -> (Self, Option<Writer>) {
        let path = std::env::var_os("GLYPH_LIBRARY_PATH")
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|dir| dir.join("Glyph").join("library.json")));
        let mut library = Self {
            data: LibraryData::default(),
            previews: HashMap::new(),
            writer: None,
            error: Arc::new(Mutex::new(None)),
        };
        let Some(path) = path else {
            return (library, None);
        };
        match load(&path) {
            Ok(data) => library.data = data,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => library.set_error(format!("Could not read the library · {error}")),
        }
        let writer = match Writer::new(path, library.error.clone()) {
            Ok(writer) => {
                library.writer = Some(writer.sender.clone());
                Some(writer)
            }
            Err(error) => {
                library.set_error(format!("Could not start library storage · {error}"));
                None
            }
        };
        (library, writer)
    }

    pub(crate) fn remember(&mut self, path: &Path, document: &Document) {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        {
            self.record_pdf(path);
            return;
        }
        self.remember_preview(path, Preview::from_document(document));
    }

    pub(crate) fn record_pdf(&mut self, path: &Path) {
        self.data.record(path.to_path_buf(), now());
        self.persist();
    }

    pub(crate) fn file_changed(&mut self, old: &Path, new: &Path, renamed: bool) {
        let preview = self.previews.get(old).and_then(Clone::clone);
        if renamed {
            self.data.entries.retain(|entry| entry.path != new);
            if let Some(entry) = self.data.entries.iter_mut().find(|entry| entry.path == old) {
                entry.path = new.to_owned();
            } else {
                self.data.record(new.to_owned(), now());
            }
            self.previews.remove(old);
        } else {
            self.data.record(new.to_owned(), now());
        }
        if let Some(preview) = preview {
            self.previews.insert(new.to_owned(), Some(preview));
        }
        self.persist();
    }

    pub(crate) fn remember_preview(&mut self, path: &Path, preview: Preview) {
        self.data.record(path.to_owned(), now());
        self.previews.insert(path.to_owned(), Some(preview));
        self.previews
            .retain(|path, _| self.data.entries.iter().any(|entry| &entry.path == path));
        self.persist();
    }

    pub(crate) fn is_starred(&self, path: &Path) -> bool {
        self.data
            .entries
            .iter()
            .any(|entry| entry.path == path && entry.starred)
    }

    pub(crate) fn star(&mut self, path: &Path) {
        if let Some(entry) = self
            .data
            .entries
            .iter_mut()
            .find(|entry| entry.path == path)
        {
            entry.starred = !entry.starred;
            self.persist();
        }
    }

    pub(crate) fn forget(&mut self, path: &Path) {
        self.data.entries.retain(|entry| entry.path != path);
        self.previews.remove(path);
        self.persist();
    }

    pub(crate) fn persist(&self) {
        if let Some(writer) = &self.writer
            && writer.send(Some(self.data.clone())).is_err()
        {
            self.set_error("Could not update the library".into());
        }
    }

    pub(crate) fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|error| error.clone())
    }

    fn set_error(&self, message: String) {
        if let Ok(mut error) = self.error.lock() {
            *error = Some(message);
        }
    }
}

pub(crate) struct Writer {
    sender: mpsc::Sender<Option<LibraryData>>,
    worker: Option<JoinHandle<()>>,
}

impl Writer {
    fn new(path: PathBuf, error: Arc<Mutex<Option<String>>>) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Option<LibraryData>>();
        let worker = thread::Builder::new()
            .name("glyph-library".into())
            .spawn(move || {
                while let Ok(Some(mut latest)) = receiver.recv() {
                    let mut shutdown = false;
                    while let Ok(next) = receiver.try_recv() {
                        match next {
                            Some(data) => latest = data,
                            None => {
                                shutdown = true;
                                break;
                            }
                        }
                    }
                    let result = write(&path, &latest);
                    if let Ok(mut error) = error.lock() {
                        *error = result
                            .err()
                            .map(|error| format!("Could not save the library · {error}"));
                    }
                    if shutdown {
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender,
            worker: Some(worker),
        })
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.sender.send(None);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn load(path: &Path) -> io::Result<LibraryData> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_METADATA_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "library index exceeds its size limit",
        ));
    }
    let mut data: LibraryData = serde_json::from_slice(&bytes)?;
    data.entries.retain(|entry| entry.path.is_absolute());
    data.entries
        .sort_by_key(|entry| std::cmp::Reverse(entry.opened));
    data.entries.truncate(MAX_RECENT);
    Ok(data)
}

fn write(path: &Path, data: &LibraryData) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(data)?;
    // A Windows reader can temporarily hold the old index without FILE_SHARE_DELETE.
    // The writer operates off the UI thread and keeps the last complete snapshot.
    #[cfg(windows)]
    for delay in [8, 16, 32, 64, 128, 256] {
        match glyph_storage::save_metadata(path, &bytes) {
            Err(error) if matches!(error.raw_os_error(), Some(5 | 32 | 33)) => {
                thread::sleep(std::time::Duration::from_millis(delay))
            }
            result => return result,
        }
    }
    glyph_storage::save_metadata(path, &bytes)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn library_write_recovers_when_a_reader_briefly_blocks_replacement() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = tempfile::tempdir().unwrap();
        let index = folder.path().join("library.json");
        std::fs::write(&index, b"{}").unwrap();
        let reader = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&index)
            .unwrap();
        thread::scope(|scope| {
            let writing = scope.spawn(|| {
                write(
                    &index,
                    &LibraryData {
                        list_view: true,
                        ..Default::default()
                    },
                )
            });
            thread::sleep(std::time::Duration::from_millis(70));
            drop(reader);
            writing.join().unwrap().unwrap();
        });
        assert!(load(&index).unwrap().list_view);
    }

    #[test]
    fn duplicate_snippet_in_a_pack_leaves_existing_snippets_untouched() {
        let mut data = LibraryData::default();
        let snippet = |name: &str| Snippet {
            name: name.into(),
            text: "Пример".into(),
        };
        data.add_snippets(vec![snippet("Подпись")]).unwrap();
        assert!(
            data.add_snippets(vec![snippet("Пример"), snippet("Подпись")])
                .is_err()
        );
        assert_eq!(data.snippets.len(), 1);
        let roundtrip: LibraryData =
            serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(roundtrip.snippets[0].text, "Пример");
    }

    #[test]
    fn menu_changes_keep_metadata_with_the_correct_document() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first.txt");
        let renamed = root.path().join("new.txt");
        let copy = root.path().join("copy.txt");
        let mut library = Library {
            data: LibraryData::default(),
            previews: HashMap::new(),
            writer: None,
            error: Arc::new(Mutex::new(None)),
        };
        library.remember_preview(
            &first,
            Preview {
                title: "Original".into(),
                paragraphs: Vec::new(),
            },
        );
        library.star(&first);
        library.file_changed(&first, &renamed, true);
        library.file_changed(&renamed, &copy, false);
        assert!(library.is_starred(&renamed));
        assert!(!library.is_starred(&copy));
        assert!(!library.previews.contains_key(&first));
        assert_eq!(library.previews[&copy].as_ref().unwrap().title, "Original");
        library.forget(&renamed);
        assert_eq!(library.data.entries.len(), 1);
        assert_eq!(library.data.entries[0].path, copy);
    }

    #[test]
    fn reopening_moves_a_document_to_the_front_and_preserves_its_star() {
        let a = PathBuf::from("alpha.glyph");
        let b = PathBuf::from("beta.glyph");
        let mut data = LibraryData::default();
        data.record(a.clone(), 1);
        data.entries[0].starred = true;
        data.record(b.clone(), 2);
        data.record(a.clone(), 3);
        assert_eq!(data.entries.len(), 2);
        assert_eq!(data.entries[0].path, a);
        assert_eq!(data.entries[0].opened, 3);
        assert!(data.entries[0].starred);
        assert_eq!(data.entries(Section::Favorites, "ALPHA").len(), 1);
        assert_eq!(data.entries(Section::Recent, "beta")[0].path, b);
    }

    #[test]
    fn closing_flushes_the_last_theme_and_library_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("library.json");
        let writer = Writer::new(index.clone(), Arc::new(Mutex::new(None))).unwrap();
        let mut data = LibraryData::default();
        let document = dir.path().join("Letter.glyph");
        data.record(document.clone(), 42);
        writer.sender.send(Some(data.clone())).unwrap();
        data.appearance = Appearance::Cyberpunk;
        data.list_view = true;
        data.entries[0].starred = true;
        writer.sender.send(Some(data)).unwrap();
        drop(writer);

        let restored = load(&index).unwrap();
        assert_eq!(restored.appearance, Appearance::Cyberpunk);
        assert!(restored.list_view);
        assert_eq!(restored.entries(Section::Favorites, "")[0].path, document);
    }
}
