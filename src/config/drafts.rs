//! Session drafts: unsaved untitled documents kept across app restarts.
//!
//! When an editor window closes, every untitled tab with unsaved content is
//! written to `<config>/drafts/<id>.md` instead of prompting, and the next
//! launch reopens those drafts as unsaved tabs. A restored draft stays on
//! disk under its id until its tab is saved or discarded, and is written again
//! under the same id when its window closes: a crash (or a power cut) after
//! the restore does not lose it.
//!
//! The store is only active when [`SessionDrafts::init`] installed it as a
//! global, which `main` does; tests and other embedders keep the plain
//! unsaved-changes prompt unless they install a store explicitly.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context as _;
use gpui::{App, Global};

use super::VelinConfigDirs;

const DRAFT_EXTENSION: &str = "md";

/// Directory-backed draft store installed as a GPUI global.
#[derive(Debug, Clone)]
pub(crate) struct SessionDrafts {
    dir: PathBuf,
}

impl Global for SessionDrafts {}

impl SessionDrafts {
    /// Installs the store rooted in the platform config directory.
    pub(crate) fn init(cx: &mut App) {
        match VelinConfigDirs::from_system() {
            Ok(dirs) => cx.set_global(Self::new(dirs.drafts_dir())),
            Err(err) => eprintln!("session drafts disabled: {err}"),
        }
    }

    pub(crate) fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Returns the installed store, if draft keeping is enabled.
    pub(crate) fn get(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    #[cfg(test)]
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// A new draft id. Ids sort in creation order, which is the order drafts
    /// are restored in.
    pub(crate) fn new_draft_id() -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        format!("{nanos:024}-{}", uuid::Uuid::new_v4().simple())
    }

    fn draft_path(&self, id: &str) -> PathBuf {
        self.dir.join(id).with_extension(DRAFT_EXTENSION)
    }

    /// Writes (or overwrites) the draft stored under `id`.
    pub(crate) fn write(&self, id: &str, markdown: &str) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("failed to create '{}'", self.dir.display()))?;
        let path = self.draft_path(id);
        crate::atomic_write::write_atomic(&path, markdown)
            .with_context(|| format!("failed to write '{}'", path.display()))
    }

    /// Deletes the draft stored under `id`, if any.
    pub(crate) fn remove(&self, id: &str) {
        let path = self.draft_path(id);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => eprintln!("failed to remove draft '{}': {err}", path.display()),
        }
    }

    /// Reads every stored draft in creation order as `(id, markdown)`.
    /// The files stay until [`Self::remove`] or the next [`Self::write`]
    /// under the same id; empty drafts are deleted, unreadable ones left in
    /// place and reported.
    pub(crate) fn load_all(&self) -> Vec<(String, String)> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(err) => {
                eprintln!("failed to read drafts in '{}': {err}", self.dir.display());
                return Vec::new();
            }
        };

        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| is_draft_file(path))
            .collect();
        paths.sort();

        let mut drafts = Vec::with_capacity(paths.len());
        for path in paths {
            let Some(id) = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
            else {
                continue;
            };
            match std::fs::read_to_string(&path) {
                Ok(markdown) if markdown.trim().is_empty() => self.remove(&id),
                Ok(markdown) => drafts.push((id, markdown)),
                Err(err) => eprintln!("failed to read draft '{}': {err}", path.display()),
            }
        }
        drafts
    }
}

fn is_draft_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|extension| extension == DRAFT_EXTENSION)
}

#[cfg(test)]
mod tests {
    use super::SessionDrafts;

    fn temp_store() -> SessionDrafts {
        SessionDrafts::new(
            std::env::temp_dir().join(format!("velin-drafts-{}", uuid::Uuid::new_v4())),
        )
    }

    fn texts(store: &SessionDrafts) -> Vec<String> {
        store
            .load_all()
            .into_iter()
            .map(|(_, markdown)| markdown)
            .collect()
    }

    #[test]
    fn missing_draft_directory_restores_nothing() {
        let store = temp_store();
        assert!(store.load_all().is_empty());
        assert!(!store.dir().exists());
    }

    #[test]
    fn drafts_restore_in_creation_order_and_stay_until_removed() {
        let store = temp_store();
        let first = SessionDrafts::new_draft_id();
        let second = SessionDrafts::new_draft_id();
        assert!(first < second, "draft ids sort in creation order");

        store.write(&second, "second draft").unwrap();
        store.write(&first, "first draft").unwrap();
        store.write(&first, "first draft, edited").unwrap();

        assert_eq!(texts(&store), ["first draft, edited", "second draft"]);
        let ids = store
            .load_all()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        assert_eq!(ids, [first.clone(), second.clone()]);
        // Loading does not consume them; removing does.
        assert_eq!(texts(&store).len(), 2);
        store.remove(&first);
        store.remove(&second);
        assert!(store.load_all().is_empty());

        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn removed_and_blank_drafts_are_not_restored() {
        let store = temp_store();
        let kept = SessionDrafts::new_draft_id();
        let removed = SessionDrafts::new_draft_id();
        let blank = SessionDrafts::new_draft_id();
        store.write(&kept, "kept").unwrap();
        store.write(&removed, "removed").unwrap();
        store.write(&blank, "  \n").unwrap();
        store.remove(&removed);
        store.remove("never-written");

        assert_eq!(texts(&store), ["kept"]);

        let _ = std::fs::remove_dir_all(store.dir());
    }
}
