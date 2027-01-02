use std::path::{Path, PathBuf};

use rune::tok::{self, type_};
use rune::{El, FileDialogOptions, MenuItem, Tx, col, row, text};
use rune_kit_core::{Button, Kit};

use crate::{
    State,
    tabs::{RenderRevision, TabId, Tabs},
};

pub const SCROLL_X: &str = "scroll-x-scroll-area/scroll-x";
pub const SCROLL_Y: &str = "scroll-scroll-area/scroll";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MenuAvailability {
    pub movie: bool,
    pub export: bool,
    #[cfg(feature = "solidcraft")]
    pub studio: bool,
}

#[derive(Default)]
pub(crate) struct MenuState {
    pub available: MenuAvailability,
    observed: Option<RenderRevision>,
    handle: Option<rune::AppHandle<State>>,
}

impl MenuState {
    pub fn install(&mut self, handle: rune::AppHandle<State>) {
        self.handle = Some(handle);
    }

    pub fn poll(&mut self, tabs: &Tabs) {
        let revision = tabs.revision();
        if self.observed == revision {
            return;
        }
        self.observed = revision;
        let available =
            tabs.active()
                .map_or_else(MenuAvailability::default, |tab| MenuAvailability {
                    movie: cfg!(target_os = "macos")
                        && tab.document.is_model()
                        && scadence_openscad::model::read(&tab.document.edit.text).is_ok_and(
                            |model| !model.sketches.is_empty() || !model.features.is_empty(),
                        ),
                    export: tab.document.is_model() || tab.document.is_scad(),
                    #[cfg(feature = "solidcraft")]
                    studio: crate::studio::available(tab),
                });
        if available != self.available {
            self.available = available;
            if let Some(handle) = &self.handle {
                let _ = handle.set_menu(crate::application_menu(available));
            }
        }
    }
}

pub fn menu(available: MenuAvailability) -> Vec<MenuItem<State>> {
    vec![
        item("New", "file-new", "mod+n", new_file),
        item("Open File…", "file-open", "mod+o", choose_file),
        item(
            "Open Folder…",
            "file-open-folder",
            "mod+shift+o",
            choose_folder,
        ),
        MenuItem::separator().menu("File"),
        item("Save", "file-save", "mod+s", |s, tx| {
            if let Some(id) = s.tabs.active_id() {
                save(s, id, false, tx);
            }
        }),
        item("Save As…", "file-save-as", "mod+shift+s", |s, tx| {
            if let Some(id) = s.tabs.active_id() {
                save_as(s, id, false, tx);
            }
        }),
        MenuItem::new("Export…", crate::export::choose_output)
            .id("file-export")
            .menu("File")
            .enabled(available.export),
        #[cfg(feature = "solidcraft")]
        MenuItem::new("Studio…", crate::studio::open)
            .id("file-studio")
            .menu("File")
            .enabled(available.studio),
        MenuItem::new("Export Build Movie…", crate::movie::choose_output)
            .id("file-export-build-movie")
            .menu("File")
            .enabled(available.movie),
        item("Close Tab", "file-close-tab", "mod+w", |s, tx| {
            if let Some(id) = s.tabs.active_id() {
                request_close(s, id, tx);
            }
        }),
        MenuItem::separator().menu("File"),
        item("Re-render", "file-render", "mod+shift+r", |s, tx| {
            s.render.request(&s.tabs, tx)
        }),
    ]
}

pub fn new_file(state: &mut State, tx: &mut Tx) {
    after_scroll(state, tx, |s, tx| {
        s.tabs.new_untitled();
        s.file_error = None;
        refresh_preview(s, tx);
    });
}

fn item(label: &str, id: &str, keys: &str, action: fn(&mut State, &mut Tx)) -> MenuItem<State> {
    MenuItem::new(label, action)
        .id(id)
        .menu("File")
        .key_equivalent(keys.parse().expect("valid File menu shortcut"))
}

pub fn title(state: &State) -> String {
    state.tabs.active().map_or_else(
        || "Scadence".into(),
        |tab| format!("Scadence — {}", tab_name(&tab.document)),
    )
}

fn tab_name(document: &crate::document::Document) -> String {
    format!(
        "{}{}",
        document.name(),
        if document.is_dirty() { "*" } else { "" }
    )
}

pub fn sync_title(state: &mut State, tx: &mut Tx) {
    let title = title(state);
    if state.window_title != title {
        state.window_title = title.clone();
        tx.set_title(title);
    }
}

fn after_scroll(
    state: &mut State,
    tx: &mut Tx,
    switch: impl FnOnce(&mut State, &mut Tx) + 'static,
) {
    let Some(id) = state.tabs.active_id() else {
        switch(state, tx);
        return;
    };
    tx.read_scroll_offset(SCROLL_X, move |s: &mut State, pos, _| {
        if let (Some(tab), Some(pos)) = (s.tabs.get_mut(id), pos) {
            tab.scroll[0] = pos.offset[0];
        }
    });
    tx.read_scroll_offset(SCROLL_Y, move |s: &mut State, pos, tx| {
        if let Some(tab) = s.tabs.active_mut().filter(|tab| tab.id == id) {
            if let Some(pos) = pos {
                tab.scroll[1] = pos.offset[1];
            }
            tx.blur();
            switch(s, tx);
        }
    });
}

pub fn choose_file(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Open File".into(),
        directory: state.project.root().map(Path::to_owned),
        ..Default::default()
    };
    tx.open_file(options, |s: &mut State, result, tx| match result {
        Ok(Some(path)) => open_path(s, path, tx),
        Ok(None) => {}
        Err(e) => s.file_error = Some(format!("Open failed: {e}")),
    });
}

pub fn choose_folder(state: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Open Project Folder".into(),
        directory: state.project.root().map(Path::to_owned),
        ..Default::default()
    };
    tx.open_folder(options, |s: &mut State, result, _| match result {
        Ok(Some(path)) => {
            s.file_error = s
                .project
                .open(&path)
                .err()
                .map(|e| format!("Open folder failed: {e}"))
        }
        Ok(None) => {}
        Err(e) => s.file_error = Some(format!("Open folder failed: {e}")),
    });
}

pub(super) fn open_path(state: &mut State, path: PathBuf, tx: &mut Tx) {
    if state
        .tabs
        .active_id()
        .is_some_and(|id| state.tabs.find_file(&path) == Some(id))
    {
        return;
    }
    after_scroll(state, tx, move |s, tx| match s.tabs.open(&path) {
        Ok(()) => {
            if let Some(id) = s.tabs.active_id() {
                reveal(s, id);
            }
            refresh_preview(s, tx);
        }
        Err(e) => s.file_error = Some(format!("Open failed for {}: {e}", path.display())),
    });
}

fn select_tab(state: &mut State, id: TabId, tx: &mut Tx) {
    if Some(id) != state.tabs.active_id() {
        after_scroll(state, tx, move |s, tx| {
            s.tabs.activate(id);
            s.file_error = None;
            refresh_preview(s, tx);
        });
    }
}

fn save(state: &mut State, id: TabId, close_after: bool, tx: &mut Tx) {
    let Some(tab) = state.tabs.get_mut(id) else {
        return;
    };
    if tab.document.path().is_none() {
        save_as(state, id, close_after, tx);
        return;
    }
    match tab.document.save() {
        Ok(()) => saved(state, id, close_after, tx),
        Err(e) => state.file_error = Some(format!("Save failed: {e}")),
    }
}

fn save_as(state: &mut State, id: TabId, close_after: bool, tx: &mut Tx) {
    let Some(tab) = state.tabs.get(id) else {
        return;
    };
    let directory = tab
        .document
        .path()
        .and_then(Path::parent)
        .or_else(|| state.project.root())
        .map(Path::to_owned);
    let options = FileDialogOptions {
        title: "Save File As".into(),
        directory,
        file_name: Some(tab.document.name()),
        ..Default::default()
    };
    tx.save_file(options, move |s: &mut State, result, tx| match result {
        Ok(Some(path)) => {
            let result = std::path::absolute(&path).and_then(|mut path| {
                if s.tabs.get(id).is_some_and(|tab| tab.document.is_model())
                    && path.extension().is_none()
                {
                    path.set_extension("scadence");
                }
                if s.tabs.find_file(&path).is_some_and(|open| open != id) {
                    return Err(std::io::Error::other(
                        "That file is already open in another tab.",
                    ));
                }
                let tab = s
                    .tabs
                    .get_mut(id)
                    .ok_or_else(|| std::io::Error::other("The tab was closed."))?;
                tab.document.save_as(&path)
            });
            match result {
                Ok(()) => saved(s, id, close_after, tx),
                Err(e) => s.file_error = Some(format!("Save As failed: {e}")),
            }
        }
        Ok(None) => {}
        Err(e) => s.file_error = Some(format!("Save As failed: {e}")),
    });
}

fn saved(state: &mut State, id: TabId, close_after: bool, tx: &mut Tx) {
    if let Some(path) = state
        .tabs
        .get(id)
        .and_then(|tab| tab.document.path())
        .map(Path::to_owned)
    {
        state.render.file_saved(&path, &mut state.tabs, tx);
    }
    reveal(state, id);
    if close_after {
        close_tab(state, id, tx);
    } else {
        sync_title(state, tx);
    }
}

fn reveal(state: &mut State, id: TabId) {
    state.file_error = state
        .tabs
        .get(id)
        .and_then(|tab| tab.document.path())
        .and_then(|path| state.project.reveal(path).err())
        .map(|e| format!("Project tree unavailable: {e}"));
}

fn refresh_preview(state: &mut State, tx: &mut Tx) {
    state.cube_hover = None;
    state.render.request(&state.tabs, tx);
    sync_title(state, tx);
}

fn request_close(state: &mut State, id: TabId, tx: &mut Tx) {
    if state
        .tabs
        .get(id)
        .is_some_and(|tab| tab.document.is_dirty())
    {
        state.close_prompt = Some(id);
    } else {
        close_tab(state, id, tx);
    }
}

fn close_tab(state: &mut State, id: TabId, tx: &mut Tx) {
    if state.close_prompt == Some(id) {
        state.close_prompt = None;
    }
    let previous = state.tabs.active_id();
    state.tabs.close(id);
    if state.tabs.active_id() != previous {
        tx.blur();
        refresh_preview(state, tx);
    }
}

pub fn tab_strip(state: &State, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let mut strip = row()
        .key("project-tabs")
        .w_full()
        .h(32.0)
        .gap(4.0)
        .scroll_x();
    for tab in state.tabs.entries() {
        let id = tab.id;
        let name = tab_name(&tab.document);
        let selected = state.tabs.active_id() == Some(id);
        strip =
            strip.child(
                row()
                    .key(format!("tab-row-{id}"))
                    .gap(2.0)
                    .h(30.0)
                    .items_center()
                    .radius(5.0)
                    .fill(if selected {
                        theme.control_off
                    } else {
                        theme.bg
                    })
                    .child(
                        row()
                            .key(format!("tab-{id}"))
                            .min_w(0.0)
                            .max_w(164.0)
                            .h_full()
                            .items_center()
                            .px(7.0)
                            .role("tab")
                            .label(name.clone())
                            .on_press(move |s: &mut State, tx: &mut Tx| select_tab(s, id, tx))
                            .child(text(name).truncate_fade().font(type_::BODY).color(
                                if selected {
                                    theme.text
                                } else {
                                    theme.text_secondary
                                },
                            )),
                    )
                    .child(
                        row()
                            .key(format!("close-tab-{id}"))
                            .size(24.0, 27.0)
                            .center()
                            .role("button")
                            .label(format!("Close {}", tab.document.name()))
                            .on_press(move |s: &mut State, tx: &mut Tx| request_close(s, id, tx))
                            .child(text("×").font(type_::BODY).color(theme.text_secondary)),
                    ),
            );
    }
    let mut stack = col().w_full().gap(6.0).child(strip);
    if let Some(tab) = state.close_prompt.and_then(|id| state.tabs.get(id)) {
        let id = tab.id;
        stack = stack.child(
            row()
                .items_center()
                .gap(8.0)
                .padding(6.0)
                .fill(theme.control_off)
                .child(
                    text(format!("Save changes to {}?", tab.document.name()))
                        .min_w(0.0)
                        .shrink()
                        .truncate_fade()
                        .font(type_::BODY)
                        .color(theme.text),
                )
                .child(
                    Button::new("Save")
                        .on_press(move |s: &mut State, tx: &mut Tx| save(s, id, true, tx))
                        .build(kit)
                        .key("close-save"),
                )
                .child(
                    Button::new("Discard")
                        .on_press(move |s: &mut State, tx: &mut Tx| close_tab(s, id, tx))
                        .build(kit)
                        .key("close-discard"),
                )
                .child(
                    Button::new("Cancel")
                        .on_press(|s: &mut State| s.close_prompt = None)
                        .build(kit)
                        .key("close-cancel"),
                ),
        );
    }
    stack
}

pub(crate) fn navigator(state: &State, kit: &Kit, width: f32, items: impl FnOnce() -> El) -> El {
    let header = row()
        .grow(1.0)
        .gap(4.0)
        .child(
            Button::new("Items")
                .disabled(!state.project_tab)
                .on_press(|s: &mut State| s.project_tab = false)
                .build(kit)
                .key("panel-items-tab"),
        )
        .child(
            Button::new("Project")
                .disabled(state.project_tab)
                .on_press(|s: &mut State| s.project_tab = true)
                .build(kit)
                .key("panel-project-tab"),
        );
    let content = if state.project_tab {
        tree(state)
    } else {
        items()
    };
    crate::modeling::drawer_with_header(
        kit,
        "model-items",
        header,
        width,
        crate::modeling::close_button(kit, "model-items-close", "Close panel", |s| {
            s.items_closed = true
        }),
        content,
    )
}

pub(crate) fn non_model_navigator(state: &State, kit: &Kit) -> El {
    let mut rail = row()
        .key("file-navigator")
        .pin(Some(8.), Some(8.), None, Some(8.))
        .items_start()
        .gap(6.);
    if !state.items_closed {
        rail = rail.child(navigator(state, kit, 213., || {
            text("No model items").color(kit.c.text_muted)
        }));
    }
    rail.child(
        Button::new(if state.items_closed {
            "Open panel"
        } else {
            "Hide panel"
        })
        .on_press(|s: &mut State| s.items_closed = !s.items_closed)
        .build(kit)
        .key("model-items-toggle"),
    )
}

pub(crate) fn error_banner(state: &State, kit: &Kit) -> Option<El> {
    state.file_error.as_ref().map(|error| {
        row()
            .key("file-error")
            .w_full()
            .padding(8.)
            .child(text(error).font(type_::BODY).color(kit.c.danger.fg).wrap())
    })
}

fn tree(state: &State) -> El {
    let theme = tok::theme(true);
    let mut list = col().w_full();
    if let Some(root) = state.project.root() {
        let name = root
            .file_name()
            .unwrap_or(root.as_os_str())
            .to_string_lossy()
            .into_owned();
        list = list.child(
            text(name)
                .font(type_::BODY)
                .color(theme.text)
                .truncate_fade(),
        );
        for entry in &state.project.entries {
            let path = entry.path.clone();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let marker = if entry.expanded {
                "▾"
            } else if entry.directory {
                "▸"
            } else {
                ""
            };
            let directory = entry.directory;
            let active =
                state.tabs.active().and_then(|tab| tab.document.path()) == Some(path.as_path());
            let mut item = row()
                .key(format!("project:{}", path.display()))
                .w_full()
                .h(24.0)
                .items_center()
                .gap(4.0)
                .px(6.0 + 8.0 * entry.depth.min(12) as f32)
                .child(
                    text(marker)
                        .w(12.0)
                        .font(type_::BODY)
                        .color(theme.text_secondary),
                )
                .child(
                    text(name.clone())
                        .min_w(0.0)
                        .truncate_fade()
                        .font(type_::BODY)
                        .color(theme.text),
                );
            if active {
                item = item.fill(theme.control_off).radius(4.0);
            }
            list = list.child(item.role("button").label(name).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    if directory {
                        s.file_error = s
                            .project
                            .toggle(&path)
                            .err()
                            .map(|e| format!("Open folder failed: {e}"));
                    } else {
                        open_path(s, path.clone(), tx);
                    }
                },
            ));
        }
    } else {
        list = list.child(
            text("File → Open Folder…")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    list.key("project-tree")
}
