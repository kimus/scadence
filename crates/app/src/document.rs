use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rune::TextEdit;

pub type Revision = (u64, u64);

pub struct Document {
    pub edit: TextEdit,
    path: Option<PathBuf>,
    saved_revision: u64,
    saved_text: String,
    generation: u64,
    untitled_model: bool,
}

impl Default for Document {
    fn default() -> Self {
        Self::new("", None)
    }
}

impl Document {
    fn new(text: &str, path: Option<PathBuf>) -> Self {
        let mut edit = TextEdit::new(text);
        edit.set_caret(0);
        let saved_revision = edit.content_revision();
        Self {
            edit,
            path,
            saved_revision,
            saved_text: text.to_owned(),
            generation: 0,
            untitled_model: false,
        }
    }

    pub(super) fn replay_snapshot(text: &str, path: Option<PathBuf>) -> Self {
        Self {
            untitled_model: path.is_none(),
            ..Self::new(text, path)
        }
    }

    pub fn new_model() -> Self {
        Self {
            untitled_model: true,
            ..Self::new(scadence_openscad::model::STARTER, None)
        }
    }

    pub fn revision(&self) -> Revision {
        (self.generation, self.edit.content_revision())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_scad(&self) -> bool {
        !self.is_model() && self.path().is_none_or(is_scad)
    }

    pub fn is_model(&self) -> bool {
        self.untitled_model
            || self
                .path()
                .and_then(Path::extension)
                .is_some_and(|ext| ext.eq_ignore_ascii_case("scadence"))
    }

    pub fn is_dirty(&self) -> bool {
        self.edit.content_revision() != self.saved_revision && self.edit.text != self.saved_text
    }

    pub fn name(&self) -> String {
        self.path().and_then(Path::file_name).map_or_else(
            || {
                if self.is_model() {
                    "Untitled.scadence".into()
                } else {
                    "Untitled.scad".into()
                }
            },
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub fn open(&mut self, path: &Path) -> io::Result<()> {
        if self.is_dirty() {
            return Err(io::Error::other(
                "Save or discard your edits before opening another file.",
            ));
        }
        let path = std::path::absolute(path)?;
        let text = fs::read_to_string(&path)?;
        if text.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Choose a text file, not a binary file.",
            ));
        }
        let generation = self.generation + 1;
        *self = Self::new(&text, Some(path));
        self.generation = generation;
        Ok(())
    }

    pub fn save(&mut self) -> io::Result<()> {
        let path = self
            .path()
            .ok_or_else(|| io::Error::other("Choose a path before saving."))?;
        write_atomically(path, &self.edit.text, false)?;
        self.mark_saved();
        Ok(())
    }

    pub fn save_as(&mut self, path: &Path) -> io::Result<()> {
        let mut path = std::path::absolute(path)?;
        if self.is_model() {
            if path.extension().is_none() {
                path.set_extension("scadence");
            } else if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("scadence"))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Save visual models as .scadence.",
                ));
            }
        }
        write_atomically(&path, &self.edit.text, true)?;
        self.untitled_model = false;
        if self.path() != Some(&path) {
            self.generation += 1;
        }
        self.path = Some(path);
        self.mark_saved();
        Ok(())
    }

    fn mark_saved(&mut self) {
        self.saved_revision = self.edit.content_revision();
        self.saved_text.clone_from(&self.edit.text);
    }
}

fn is_scad(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("scad"))
}

fn write_atomically(path: &Path, text: &str, create: bool) -> io::Result<()> {
    // Replace an existing symlink's target, not the symlink itself.
    let (target, permissions) = match fs::symlink_metadata(path) {
        Ok(_) => {
            let target = path.canonicalize()?;
            let permissions = fs::metadata(&target)?.permissions();
            if permissions.readonly() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "The file is read-only.",
                ));
            }
            (target, Some(permissions))
        }
        Err(e) if create && e.kind() == io::ErrorKind::NotFound => (path.to_owned(), None),
        Err(e) => return Err(e),
    };
    let parent = target
        .parent()
        .ok_or_else(|| io::Error::other("The file has no parent directory."))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    if let Some(permissions) = permissions {
        file.as_file().set_permissions(permissions)?;
        file.persist(target)?;
    } else {
        file.persist_noclobber(target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_to_the_saved_text_clears_dirty_state() {
        let mut doc = Document::default();
        doc.edit.replace_text("sphere(5);");
        assert!(doc.is_dirty());
        doc.edit.replace_text("");
        assert!(!doc.is_dirty());
    }

    #[test]
    fn save_as_names_and_cleans_the_untitled_buffer() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut doc = Document::default();
        doc.edit.insert_user("// changed\n");
        let before = doc.revision();
        doc.save_as(&dir.path().join("model.scad"))?;
        assert_eq!(doc.name(), "model.scad");
        assert_eq!(fs::read_to_string(doc.path().unwrap())?, doc.edit.text);
        assert!(!doc.is_dirty());
        assert_ne!(before, doc.revision());
        Ok(())
    }

    #[test]
    fn opens_and_saves_text_without_requiring_an_extension() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let markdown = dir.path().join("README.md");
        let copy = dir.path().join("README");
        fs::write(&markdown, "# Project\n")?;
        let mut doc = Document::default();
        doc.open(&markdown)?;
        assert!(!doc.is_scad());
        doc.edit.replace_text("# Updated\n");
        doc.save_as(&copy)?;
        assert_eq!(doc.path(), Some(copy.as_path()));
        assert_eq!(fs::read_to_string(copy)?, "# Updated\n");
        Ok(())
    }

    #[test]
    fn saves_edits_to_the_opened_path() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("cube.scad");
        fs::write(&path, "cube(5);\n")?;
        let mut doc = Document::default();
        doc.open(&path)?;
        assert!(!doc.is_dirty());
        doc.edit.insert_user("// changed\n");
        assert!(doc.is_dirty());
        doc.save()?;
        assert_eq!(fs::read_to_string(&path)?, doc.edit.text);
        assert!(!doc.is_dirty());
        Ok(())
    }

    #[test]
    fn failed_save_keeps_edits_and_rejects_replacing_the_document() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("cube.scad");
        let other_path = directory.path().join("sphere.scad");
        fs::write(&path, "cube(5);\n")?;
        fs::write(&other_path, "sphere(5);\n")?;
        let mut doc = Document::default();
        doc.open(&path)?;
        doc.edit.insert_user("// unsaved\n");
        let edited = doc.edit.text.clone();
        let mut permissions = fs::metadata(&path)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions)?;

        assert_eq!(
            doc.save().unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read_to_string(&path)?, "cube(5);\n");
        assert!(doc.open(&other_path).is_err());
        assert!(doc.is_dirty());
        assert_eq!(doc.path(), Some(path.as_path()));
        assert_eq!(doc.edit.text, edited);
        Ok(())
    }
}
