use std::io;
use std::path::Path;

use crate::{
    document::{Document, Revision},
    preview::Camera,
    render::PreviewResult,
};

pub type TabId = u64;
pub type RenderRevision = (TabId, Revision, u64, u64);

pub struct Tab {
    pub id: TabId,
    pub document: Document,
    pub scroll: [f32; 2],
    pub camera: Camera,
    pub preview: PreviewResult,
    pub customize: crate::customize::Customize,
    dependency_revision: u64,
    pub show_model_code: bool,
    pub model_ui: crate::modeling::ModelUi,
    pub(crate) replay_boundary: Option<usize>,
    pub(crate) movie_visual: crate::movie_presentation::Visual,
}

impl Tab {
    pub fn render_revision(&self) -> RenderRevision {
        (
            self.id,
            self.document.revision(),
            self.customize.revision,
            self.replay_boundary
                .map_or(self.dependency_revision, |end| end as u64),
        )
    }

    fn new(id: TabId, document: Document) -> Self {
        Self {
            id,
            document,
            scroll: [0.0; 2],
            camera: Camera::default(),
            preview: PreviewResult::default(),
            customize: crate::customize::Customize::default(),
            dependency_revision: 0,
            show_model_code: false,
            model_ui: crate::modeling::ModelUi::default(),
            replay_boundary: None,
            movie_visual: Default::default(),
        }
    }
}

#[derive(Default)]
pub struct Tabs {
    entries: Vec<Tab>,
    active: usize,
    next_id: TabId,
}

impl Tabs {
    pub fn entries(&self) -> &[Tab] {
        &self.entries
    }
    pub fn active(&self) -> Option<&Tab> {
        self.entries.get(self.active)
    }
    pub fn active_mut(&mut self) -> Option<&mut Tab> {
        self.entries.get_mut(self.active)
    }
    pub fn active_id(&self) -> Option<TabId> {
        self.active().map(|tab| tab.id)
    }
    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.entries.iter().find(|t| t.id == id)
    }
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.entries.iter_mut().find(|t| t.id == id)
    }

    pub fn invalidate_dependency(&mut self, path: &Path) -> bool {
        let active = self.active;
        let mut refresh_active = false;
        for (index, tab) in self.entries.iter_mut().enumerate() {
            if tab.preview.dependencies.contains(path) {
                tab.dependency_revision += 1;
                refresh_active |= index == active;
            }
        }
        refresh_active
    }

    pub fn revision(&self) -> Option<RenderRevision> {
        self.active().map(Tab::render_revision)
    }

    pub fn activate(&mut self, id: TabId) {
        if let Some(index) = self.entries.iter().position(|tab| tab.id == id) {
            if index != self.active {
                let previous = &mut self.entries[self.active];
                previous.document.edit.focused = false;
                previous.camera.appearance_open = false;
                crate::modeling::cancel_tools(previous);
                crate::modeling::parameters::discard(previous);
            }
            self.active = index;
        }
    }

    pub fn find_file(&self, path: &Path) -> Option<TabId> {
        let canonical = path.canonicalize().ok();
        self.entries.iter().find_map(|tab| {
            let opened = tab.document.path()?;
            (opened == path
                || canonical
                    .as_ref()
                    .is_some_and(|p| opened.canonicalize().ok().as_ref() == Some(p)))
            .then_some(tab.id)
        })
    }

    pub fn open(&mut self, path: &Path) -> io::Result<()> {
        if let Some(id) = self.find_file(path) {
            self.activate(id);
            return Ok(());
        }
        let mut document = Document::default();
        document.open(path)?;
        self.push(document);
        Ok(())
    }

    pub fn new_untitled(&mut self) {
        self.push(Document::new_model());
    }

    pub(super) fn push(&mut self, document: Document) {
        if let Some(tab) = self.entries.get_mut(self.active) {
            tab.document.edit.focused = false;
            tab.camera.appearance_open = false;
            crate::modeling::cancel_tools(tab);
            crate::modeling::parameters::discard(tab);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.active = self.entries.len();
        self.entries.push(Tab::new(id, document));
    }

    pub fn close(&mut self, id: TabId) {
        let Some(index) = self.entries.iter().position(|tab| tab.id == id) else {
            return;
        };
        self.entries.remove(index);
        if index < self.active {
            self.active -= 1;
        } else {
            self.active = self.active.min(self.entries.len().saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_model_is_clean_and_closing_all_returns_to_empty() -> io::Result<()> {
        let mut tabs = Tabs::default();
        assert!(tabs.entries().is_empty());
        tabs.new_untitled();
        let starter = tabs.active().unwrap();
        let id = starter.id;
        assert_eq!(starter.document.name(), "Untitled.scadence");
        assert_eq!(starter.document.edit.text, "// scadence-model:1\n");
        assert!(starter.document.is_model());
        assert!(!starter.document.is_dirty());
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("model.scad");
        std::fs::write(&file, "sphere(4);")?;
        tabs.open(&file)?;
        assert_eq!(tabs.entries().len(), 2);
        assert!(tabs.get(id).is_some());
        tabs.close(tabs.active_id().unwrap());
        assert_eq!(tabs.active_id(), Some(id));
        tabs.close(id);
        assert!(tabs.active().is_none());
        assert!(tabs.entries().is_empty());
        Ok(())
    }

    #[test]
    fn only_dependent_tabs_are_invalidated_and_only_active_tabs_request_refresh() {
        let mut tabs = Tabs::default();
        tabs.new_untitled();
        let model = tabs.active_id().unwrap();
        let dependency = Path::new("parts.scad");
        let tab = tabs.active_mut().unwrap();
        tab.preview.dependencies.insert(dependency.to_owned());
        tab.camera.zoom = 2.0;
        let before = tab.render_revision();
        tabs.new_untitled();
        let unrelated = tabs.revision();
        assert!(!tabs.invalidate_dependency(dependency));
        assert_eq!(tabs.revision(), unrelated);
        assert_ne!(tabs.get(model).unwrap().render_revision(), before);
        tabs.activate(model);
        assert_eq!(tabs.active().unwrap().camera.zoom, 2.0);
        assert!(tabs.invalidate_dependency(dependency));
    }

    #[test]
    fn switches_between_dirty_documents_without_duplication() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("a.scad");
        let b = dir.path().join("b.scad");
        std::fs::write(&a, "cube(1);")?;
        std::fs::write(&b, "cube(2);")?;
        let mut tabs = Tabs::default();
        assert!(tabs.active().is_none());
        tabs.open(&a)?;
        let id = tabs.active().unwrap().id;
        tabs.active_mut()
            .unwrap()
            .document
            .edit
            .replace_text("cube(10);");
        tabs.active_mut().unwrap().document.edit.set_caret(5);
        tabs.active_mut().unwrap().scroll = [10.0, 60.0];
        tabs.active_mut().unwrap().camera.yaw = 0.9;
        tabs.active_mut().unwrap().camera.pitch = 0.2;
        tabs.active_mut().unwrap().camera.zoom = 2.0;
        tabs.active_mut().unwrap().preview.message = "A preview".into();
        let rev = tabs.revision();
        tabs.open(&b)?;
        assert_ne!(tabs.revision(), rev);
        assert_eq!(tabs.active().unwrap().camera.zoom, 1.0);
        assert!(tabs.active().unwrap().preview.message.is_empty());
        tabs.active_mut()
            .unwrap()
            .document
            .edit
            .replace_text("cube(20);");
        tabs.open(&a)?;
        assert_eq!(tabs.active().unwrap().id, id);
        assert_eq!(tabs.active().unwrap().document.edit.text, "cube(10);");
        assert_eq!(tabs.active().unwrap().document.edit.focus, 5);
        assert_eq!(tabs.active().unwrap().scroll, [10.0, 60.0]);
        assert_eq!(
            (
                tabs.active().unwrap().camera.yaw,
                tabs.active().unwrap().camera.pitch,
                tabs.active().unwrap().camera.zoom
            ),
            (0.9, 0.2, 2.0)
        );
        assert_eq!(tabs.active().unwrap().preview.message, "A preview");
        assert_eq!(tabs.entries().len(), 2);
        Ok(())
    }
}
