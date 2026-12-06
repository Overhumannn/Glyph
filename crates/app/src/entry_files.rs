use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Action {
    Open,
    Share,
    Duplicate,
    Rename,
    Favorite,
    Reveal,
    Forget,
    Trash,
}
pub(crate) const ACTIONS: [Action; 8] = [
    Action::Open,
    Action::Share,
    Action::Duplicate,
    Action::Rename,
    Action::Favorite,
    Action::Reveal,
    Action::Forget,
    Action::Trash,
];

impl Action {
    pub(crate) fn label(self, starred: bool) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Share => "Share file…",
            Self::Duplicate => "Make a copy",
            Self::Rename => "Rename…",
            Self::Favorite if starred => "Remove from Favorites",
            Self::Favorite => "Add to Favorites",
            Self::Reveal => "Show in folder",
            Self::Forget => "Remove from recent documents",
            Self::Trash => "Move file to Trash…",
        }
    }
}

pub(crate) enum FileChange {
    Duplicate,
    Rename(String),
    Trash,
}

impl FileChange {
    pub(crate) fn apply(&self, path: &Path) -> Result<Option<PathBuf>, String> {
        if !fs::symlink_metadata(path)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_file()
        {
            return Err("choose a regular document file".into());
        }
        match self {
            Self::Duplicate => duplicate(path).map(Some).map_err(|e| e.to_string()),
            Self::Rename(name) => {
                if name.trim().is_empty()
                    || name.ends_with(['.', ' '])
                    || name
                        .chars()
                        .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
                {
                    return Err("choose a valid file name".into());
                }
                let new = sibling(path, name);
                if new.as_os_str() != path.as_os_str() {
                    rename_new(path, &new).map_err(|e| e.to_string())?;
                }
                Ok(Some(new))
            }
            Self::Trash => {
                recycle(path)?;
                Ok(None)
            }
        }
    }
}

fn sibling(source: &Path, stem: &str) -> PathBuf {
    let mut name = std::ffi::OsString::from(stem);
    if let Some(ext) = source.extension() {
        name.push(".");
        name.push(ext);
    }
    source.with_file_name(name)
}

fn duplicate(source: &Path) -> io::Result<PathBuf> {
    let mut file = fs::File::open(source)?;
    let mut stage =
        tempfile::NamedTempFile::new_in(source.parent().unwrap_or_else(|| Path::new(".")))?;
    io::copy(&mut file, stage.as_file_mut())?;
    stage.as_file().sync_all()?;
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    for index in 1.. {
        let suffix = if index == 1 {
            "copy".to_string()
        } else {
            format!("copy {index}")
        };
        let destination = sibling(source, &format!("{stem} ({suffix})"));
        match stage.persist_noclobber(&destination) {
            Ok(_) => return Ok(destination),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => stage = error.file,
            Err(error) => return Err(error.error),
        }
    }
    unreachable!()
}

#[cfg(windows)]
fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};
    unsafe {
        MoveFileW(
            &HSTRING::from(source.as_os_str()),
            &HSTRING::from(destination.as_os_str()),
        )
    }
    .map_err(Into::into)
}
#[cfg(not(windows))]
fn rename_new(source: &Path, destination: &Path) -> io::Result<()> {
    fs::hard_link(source, destination)?;
    fs::remove_file(source)
}

#[cfg(windows)]
use crate::shell_actions::recycle;

#[cfg(not(windows))]
fn recycle(source: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Finder\" to delete (POSIX file (item 1 of argv) as alias)",
            "-e",
            "end run",
            "--",
        ])
        .arg(source)
        .output();
    #[cfg(not(target_os = "macos"))]
    let result = std::process::Command::new("gio")
        .args(["trash", "--"])
        .arg(source)
        .output();
    let out = result.map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_rename_and_collisions_preserve_the_file_and_extension() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("Глава.docx");
        fs::write(&original, b"Selected document").unwrap();
        let first = FileChange::Duplicate.apply(&original).unwrap().unwrap();
        let second = FileChange::Duplicate.apply(&original).unwrap().unwrap();
        assert_eq!(first.file_name().unwrap(), "Глава (copy).docx");
        assert_eq!(second.file_name().unwrap(), "Глава (copy 2).docx");
        assert!(FileChange::Rename("Глава".into()).apply(&first).is_err());
        assert!(
            FileChange::Rename("../escape".into())
                .apply(&first)
                .is_err()
        );
        let renamed = FileChange::Rename("Новая".into())
            .apply(&first)
            .unwrap()
            .unwrap();
        assert!(!first.exists());
        assert_eq!(renamed.file_name().unwrap(), "Новая.docx");
        for file in [original, renamed, second] {
            assert_eq!(fs::read(file).unwrap(), b"Selected document");
        }
    }
}
