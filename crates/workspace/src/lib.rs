#![forbid(unsafe_code)]

mod project;
pub use project::Project;

use std::path::PathBuf;

use scadence_editor::Document;

#[derive(Clone, Debug)]
pub struct WorkspaceDocument {
    pub path: PathBuf,
    pub document: Document,
    pub dirty: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Workspace {
    pub root: Option<PathBuf>,
    pub documents: Vec<WorkspaceDocument>,
    pub active: Option<usize>,
}

impl Workspace {
    pub fn active_document(&self) -> Option<&WorkspaceDocument> {
        self.active.and_then(|index| self.documents.get(index))
    }
}
