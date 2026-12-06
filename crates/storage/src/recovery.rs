//! Incremental recovery. Immutable paragraph objects precede alternating, atomic manifests.
//! OS file locks separate active editors from sessions abandoned by a crashed process.
use glyph_document::{BlockId, Document, DocumentLayout, Paragraph, WordSource};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

const MANIFEST_LIMIT: u64 = 64 << 20;
const OBJECT_LIMIT: u64 = 200 << 20;
const SLOTS: [&str; 2] = ["a.json", "b.json"];

#[derive(Serialize, Deserialize)]
struct Manifest {
    generation: u64,
    layout: DocumentLayout,
    blocks: Vec<String>,
    word: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    hash: String,
    payload: String,
}

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit())
}
fn read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > limit {
        return Err(invalid("recovery object size"));
    }
    Ok(buf)
}
fn manifest(dir: &Path, slot: &str) -> io::Result<Manifest> {
    let envelope: Envelope =
        serde_json::from_slice(&read(&dir.join(slot), MANIFEST_LIMIT)?).map_err(invalid)?;
    if digest(envelope.payload.as_bytes()) != envelope.hash {
        return Err(invalid("recovery manifest checksum"));
    }
    serde_json::from_str(&envelope.payload).map_err(invalid)
}
fn object<T: DeserializeOwned>(dir: &Path, key: &str) -> io::Result<T> {
    if !valid_key(key) {
        return Err(invalid("invalid recovery key"));
    }
    let data = read(&dir.join("objects").join(key), OBJECT_LIMIT)?;
    if digest(&data) != key {
        return Err(invalid("recovery object checksum"));
    }
    serde_json::from_slice(&data).map_err(invalid)
}
fn put(dir: &Path, value: &impl Serialize) -> io::Result<String> {
    let data = serde_json::to_vec(value).map_err(invalid)?;
    if data.len() as u64 > OBJECT_LIMIT {
        return Err(invalid("recovery object size"));
    }
    let key = digest(&data);
    let path = dir.join("objects").join(&key);
    if !path.is_file() {
        super::save_metadata(&path, &data)?;
    }
    Ok(key)
}

pub struct Session {
    dir: PathBuf,
    lock: Option<File>,
    generation: u64,
    blocks: HashMap<BlockId, (Weak<Paragraph>, String)>,
    word: Option<(Weak<WordSource>, String)>,
}

impl Session {
    pub fn create(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let temp = tempfile::Builder::new().prefix("draft-").tempdir_in(root)?;
        let lock = File::create(temp.path().join("lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        fs::create_dir(temp.path().join("objects"))?;
        let dir = temp.keep();
        #[cfg(unix)]
        {
            File::open(root)?.sync_all()?;
            File::open(&dir)?.sync_all()?;
        }
        Ok(Self::open(dir, lock))
    }
    fn open(dir: PathBuf, lock: File) -> Self {
        Self {
            dir,
            lock: Some(lock),
            generation: 0,
            blocks: HashMap::new(),
            word: None,
        }
    }
    /// Return only after objects and the manifest referencing them have been committed.
    pub fn checkpoint(&mut self, doc: &Document) -> io::Result<()> {
        if self.lock.is_none() {
            return Err(io::Error::other("recovery session is closed"));
        }
        let mut blocks = Vec::with_capacity(doc.blocks().len());
        let mut cache = HashMap::with_capacity(doc.blocks().len());
        for block in doc.blocks() {
            let ptr = Arc::downgrade(block);
            let key = match self.blocks.get(&block.id()) {
                Some((seen, key)) if seen.ptr_eq(&ptr) => key.clone(),
                _ => put(&self.dir, block)?,
            };
            blocks.push(key.clone());
            cache.insert(block.id(), (ptr, key));
        }
        let word = doc
            .shared_word_source()
            .map(|src| -> io::Result<_> {
                let ptr = Arc::downgrade(src);
                let key = match &self.word {
                    Some((seen, key)) if seen.ptr_eq(&ptr) => key.clone(),
                    _ => put(&self.dir, src)?,
                };
                Ok((ptr, key))
            })
            .transpose()?;
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| invalid("recovery generation"))?;
        let payload = serde_json::to_string(&Manifest {
            generation,
            layout: doc.layout(),
            blocks,
            word: word.as_ref().map(|(_, k)| k.clone()),
        })
        .map_err(invalid)?;
        let record = serde_json::to_vec(&Envelope {
            hash: digest(payload.as_bytes()),
            payload,
        })
        .map_err(invalid)?;
        if record.len() as u64 > MANIFEST_LIMIT {
            return Err(invalid("recovery manifest size"));
        }
        super::save_metadata(&self.dir.join(SLOTS[(generation % 2) as usize]), &record)?;
        self.blocks = cache;
        self.word = word;
        self.generation = generation;
        if generation.is_multiple_of(16) {
            let _ = self.collect();
        }
        Ok(())
    }
    fn collect(&self) -> io::Result<()> {
        let mut keep = HashSet::new();
        for slot in SLOTS {
            let m = manifest(&self.dir, slot)?;
            keep.extend(m.blocks);
            keep.extend(m.word);
        }
        for entry in fs::read_dir(self.dir.join("objects"))? {
            let e = entry?;
            let name = e.file_name();
            let key = name.to_string_lossy();
            if valid_key(&key) && !keep.contains(key.as_ref()) {
                fs::remove_file(e.path())?;
            }
        }
        Ok(())
    }
    pub fn is_closed(&self) -> bool {
        self.lock.is_none()
    }
    pub fn retire(&mut self) -> io::Result<()> {
        // A failed retirement write leaves the live session locked and available to retry.
        if !self.is_closed() {
            super::save_metadata(&self.dir.join("closed"), b"closed")?;
            self.lock.take();
        }
        match fs::remove_dir_all(&self.dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

/// A locked session is skipped. If the latest generation is damaged, try the previous one.
pub fn recover_next(root: &Path) -> io::Result<Option<(Session, Document)>> {
    let entries = match root.read_dir() {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut dirs = Vec::new();
    let mut damaged = false;
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() && entry.file_name().to_string_lossy().starts_with("draft-")
        {
            let dir = entry.path();
            if !dir.join("closed").is_file() && SLOTS.iter().any(|n| dir.join(n).is_file()) {
                dirs.push(dir);
            }
        }
    }
    dirs.sort_by_key(|dir| {
        std::cmp::Reverse(
            SLOTS
                .iter()
                .filter_map(|n| fs::metadata(dir.join(n)).ok()?.modified().ok())
                .max(),
        )
    });
    for dir in dirs {
        let lock = match File::options()
            .read(true)
            .write(true)
            .open(dir.join("lock"))
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => continue,
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
        if dir.join("closed").exists() {
            continue;
        }
        let mut manifests: Vec<_> = SLOTS
            .iter()
            .filter_map(|n| manifest(&dir, n).ok())
            .collect();
        manifests.sort_by_key(|m| std::cmp::Reverse(m.generation));
        for m in manifests {
            let restore = (|| -> io::Result<Document> {
                let blocks = m
                    .blocks
                    .iter()
                    .map(|k| object(&dir, k))
                    .collect::<io::Result<_>>()?;
                let word = m.word.as_deref().map(|k| object(&dir, k)).transpose()?;
                Document::from_parts(blocks, m.layout, word).map_err(invalid)
            })();
            if let Ok(document) = restore {
                let mut session = Session::open(dir, lock);
                session.generation = m.generation;
                return Ok(Some((session, document)));
            }
        }
        damaged = true;
    }
    if damaged {
        Err(invalid(
            "both recovery generations are damaged; original files are retained",
        ))
    } else {
        Ok(None)
    }
}
