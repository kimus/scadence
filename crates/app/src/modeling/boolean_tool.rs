use std::sync::Arc;

use scadence_openscad::Rendered;

use super::*;
use crate::{preview::Projection, render::DraftMesh, solid_mesh::Geometry, tabs::RenderRevision};

pub(super) struct Draft {
    op: model::SolidOperation,
    base: RenderRevision,
    version: u64,
    targets: Vec<String>,
    former_target: Option<String>,
    cutters: Vec<String>,
    anchors: BTreeMap<String, [f64; 3]>,
    keep: bool,
    preview: Option<Vec<(String, DraftMesh)>>,
    error: Option<String>,
}

fn current(tab: &Tab) -> Option<&Draft> {
    tab.model_ui
        .boolean_draft
        .as_ref()
        .filter(|draft| draft.base == tab.render_revision())
}

pub fn active(tab: &Tab) -> bool {
    current(tab).is_some()
}

pub(super) fn glyph(op: model::SolidOperation) -> Glyph {
    if op == model::SolidOperation::Subtract {
        Glyph::Subtract
    } else {
        Glyph::Intersect
    }
}

fn default_roles(tab: &Tab) -> (Option<String>, Vec<String>) {
    if !tab.model_ui.selection.has_multiple_bodies() {
        return (
            tab.model_ui.selection.single_item().map(str::to_owned),
            Vec::new(),
        );
    }
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return (None, Vec::new());
    };
    let ranked = model
        .bodies()
        .filter(|body| tab.model_ui.selection.contains_item(&body.body.id))
        .map(|body| {
            let id = &body.body.id;
            let (_, mesh) = tab.preview.bodies.iter().find(|(body, _)| body == id)?;
            let volume = scadence_openscad::mesh_volume(mesh);
            (volume.is_finite() && volume > 0.).then(|| (id.clone(), volume))
        })
        .collect::<Option<Vec<_>>>();
    let Some(mut ranked) = ranked else {
        return (None, Vec::new());
    };
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut ids = ranked.into_iter().map(|(id, _)| id);
    (ids.next(), ids.collect())
}

pub(super) fn begin(tab: &mut Tab, op: model::SolidOperation, tx: &mut Tx) {
    let (target, cutters) = default_roles(tab);
    cancel_tools(tab);
    tab.model_ui.draft_version += 1;
    tab.model_ui.boolean_draft = Some(Draft {
        op,
        base: tab.render_revision(),
        version: tab.model_ui.draft_version,
        targets: target.into_iter().collect(),
        former_target: None,
        cutters,
        anchors: BTreeMap::new(),
        keep: false,
        preview: None,
        error: None,
    });
    tx.focus("preview-surface", false);
}

fn change(tab: &mut Tab, edit: impl FnOnce(&mut Draft)) {
    if !active(tab) {
        return;
    }
    let ui = &mut tab.model_ui;
    let draft = ui.boolean_draft.as_mut().unwrap();
    edit(draft);
    ui.draft_version += 1;
    draft.version = ui.draft_version;
    draft.preview = None;
    draft.error = None;
}

pub(super) fn pick(tab: &mut Tab, id: &str) {
    pick_at(tab, id, None);
}

fn pick_at(tab: &mut Tab, id: &str, position: Option<[f64; 3]>) {
    if !model::read(&tab.document.edit.text).is_ok_and(|model| model.feature(id).is_some()) {
        return;
    }
    change(tab, |draft| {
        if let Some(position) = position {
            draft.anchors.insert(id.to_owned(), position);
        }
        let target = draft.targets.iter().position(|target| target == id);
        let cutter = draft.cutters.iter().position(|cutter| cutter == id);
        if draft.targets.is_empty() {
            draft.targets.push(id.to_owned());
            let former = draft.former_target.take();
            if let Some(i) = cutter {
                if let Some(former) = former {
                    draft.cutters[i] = former;
                } else {
                    draft.cutters.remove(i);
                }
            }
        } else if let Some(i) = target {
            draft.cutters.push(draft.targets.remove(i));
        } else if let Some(i) = cutter {
            draft.targets.push(draft.cutters.remove(i));
        } else {
            draft.cutters.push(id.to_owned());
        }
    });
}

fn remove(tab: &mut Tab, id: &str) {
    change(tab, |draft| {
        draft.targets.retain(|target| target != id);
        draft.cutters.retain(|cutter| cutter != id);
        draft.anchors.remove(id);
    });
}

pub fn click(tab: &mut Tab, point: [f32; 2], size: [f32; 2]) {
    if let Some((id, position)) =
        solid_selection::body_at(tab, point, size).map(|(id, p)| (id.to_owned(), p))
    {
        pick_at(tab, &id, Some(position));
    }
}

struct Recipe {
    steps: String,
    ids: Vec<String>,
}

fn recipe(tab: &Tab, model: &model::Model) -> Option<Recipe> {
    let draft = current(tab)?;
    if draft.targets.is_empty() || draft.cutters.is_empty() {
        return None;
    }
    let call = draft.op.call();
    let mut recipe = Recipe {
        steps: String::new(),
        ids: draft.targets.clone(),
    };
    let mut names = model.output_bindings(["result", "removed"]);
    for target in &draft.targets {
        let mut previous = model.feature(target)?.binding.clone();
        for cutter in &draft.cutters {
            let [result, removed] = names.next()?;
            let cutter = &model.feature(cutter)?.binding;
            let step = if draft.keep {
                recipe.ids.push(removed.clone());
                format!(
                    "\nconst {{ result: {result}, removed: {removed} }} = {call}({previous}, {cutter}, {{ keepRemoved: true }});\n"
                )
            } else {
                format!("\nconst {result} = {call}({previous}, {cutter});\n")
            };
            recipe.steps.push_str(&step);
            previous = result;
        }
    }
    Some(recipe)
}

pub(crate) fn preview_token(tab: &Tab) -> Option<u64> {
    let draft = current(tab)?;
    (!draft.targets.is_empty() && !draft.cutters.is_empty()).then_some(draft.version)
}

pub(crate) fn candidate(tab: &Tab) -> Option<(String, Vec<String>)> {
    let source = &tab.document.edit.text;
    let model = model::read(source).ok()?;
    let Recipe { steps, ids } = recipe(tab, &model)?;
    let (range, before, after) = model.declaration_site(source);
    let mut candidate = source.clone();
    candidate.replace_range(range, &format!("{before}{steps}{after}"));
    Some((candidate, ids))
}

pub(crate) fn publish(
    tab: &mut Tab,
    version: u64,
    result: Result<Rendered, String>,
    mut geometry: BTreeMap<String, Arc<Geometry>>,
) {
    if preview_token(tab) != Some(version) {
        return;
    }
    let draft = tab.model_ui.boolean_draft.as_mut().unwrap();
    let preview = result.and_then(|rendered| {
        let mut meshes = Vec::new();
        for (id, mesh) in rendered.bodies {
            if let Some(geometry) = geometry.remove(&id) {
                meshes.push((
                    id,
                    DraftMesh {
                        mesh: Arc::new(mesh),
                        geometry,
                    },
                ));
            }
        }
        if !draft
            .targets
            .iter()
            .all(|target| meshes.iter().any(|(id, _)| id == target))
        {
            return Err(rendered
                .step_issues
                .values()
                .find(|issue| !issue.blocked)
                .map_or_else(
                    || format!("{} produced no target body.", draft.op.label()),
                    |issue| issue.message.clone(),
                ));
        }
        Ok(meshes)
    });
    match preview {
        Ok(meshes) => draft.preview = Some(meshes),
        Err(error) => draft.error = Some(error),
    }
}

pub(crate) fn meshes(tab: &Tab) -> impl Iterator<Item = &DraftMesh> {
    current(tab)
        .and_then(|draft| draft.preview.as_deref())
        .unwrap_or_default()
        .iter()
        .map(|(_, mesh)| mesh)
}

pub(super) fn target_geometry<'a>(tab: &'a Tab, id: &str) -> Option<&'a Geometry> {
    let draft = current(tab)?;
    let (_, mesh) = draft
        .preview
        .as_ref()?
        .iter()
        .find(|(body, _)| body == id)?;
    Some(&mesh.geometry)
}

pub(crate) fn ghost(tab: &Tab, id: &str) -> bool {
    current(tab).is_some_and(|draft| !draft.keep && draft.cutters.iter().any(|cutter| cutter == id))
}

pub(crate) fn replaces(tab: &Tab, id: &str) -> bool {
    current(tab).is_some_and(|draft| {
        draft.preview.is_some()
            && (draft.targets.iter().any(|target| target == id)
                || draft.cutters.iter().any(|cutter| cutter == id))
    })
}

pub fn apply(state: &mut State, tx: &mut Tx) -> bool {
    let Some(tab) = state.tabs.active_mut() else {
        return false;
    };
    let Some(draft) = current(tab) else {
        return false;
    };
    if draft.preview.is_none() {
        return true;
    }
    if let Ok(model) = model::read(&tab.document.edit.text)
        && let Some(recipe) = recipe(tab, &model)
    {
        append(tab, &recipe.steps);
        tab.model_ui.boolean_draft = None;
        tab.model_ui.history = true;
        files::sync_title(state, tx);
    }
    true
}

pub(super) fn controls(tab: &Tab, kit: &Kit) -> El {
    let draft = current(tab).unwrap();
    let op = draft.op;
    let call = op.call();
    let id = tab.id;
    let mut list = col()
        .gap(4.)
        .child(
            action(format!("Cancel {}", op.label()), Glyph::Cancel)
                .on_press(move |s: &mut State| {
                    if let Some(tab) = s.tabs.get_mut(id) {
                        cancel_tools(tab);
                    }
                })
                .build(kit, &format!("model-{call}-cancel")),
        )
        .child(
            text(if draft.targets.is_empty() {
                "Choose a target (+)"
            } else if op == model::SolidOperation::Subtract {
                "Choose cutters (−) · click a sign to switch"
            } else {
                "Choose intersecting bodies (−) · click a sign to switch"
            })
            .wrap()
            .max_w(195.)
            .font(type_::BODY)
            .color(kit.c.text_muted)
            .key(if draft.targets.is_empty() {
                format!("model-{call}-target-hint")
            } else {
                "model-cutter-hint".into()
            }),
        );
    if draft.targets.len() == 1 {
        list = list.child(
            action("Change Target", Glyph::Box)
                .on_press(move |s: &mut State| {
                    if let Some(tab) = s.tabs.get_mut(id) {
                        change(tab, |draft| draft.former_target = draft.targets.pop());
                    }
                })
                .build(kit, &format!("model-{call}-change-target")),
        );
    }
    if let Ok(model) = model::read(&tab.document.edit.text) {
        for body in model.bodies() {
            let body_id = body.body.id.clone();
            let remove_id = body_id.clone();
            let sign = if draft.targets.contains(&body_id) {
                Some("+")
            } else if draft.cutters.contains(&body_id) {
                Some("−")
            } else {
                None
            };
            let role = if draft.targets.is_empty() {
                "target"
            } else {
                "cutter"
            };
            list = list.child(
                row()
                    .gap(4.)
                    .key(format!("model-{call}-operand-{}", body.binding))
                    .child(
                        action(
                            sign.map_or_else(
                                || body.body.name.clone(),
                                |sign| format!("{sign} {}", body.body.name),
                            ),
                            Glyph::Box,
                        )
                        .expanded(sign.is_some())
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if let Some(tab) = s.tabs.get_mut(id) {
                                pick(tab, &body_id);
                                tx.focus("preview-surface", false);
                            }
                        })
                        .build(kit, &format!("model-{call}-{role}-{}", body.binding)),
                    )
                    .children(sign.map(|_| {
                        action(format!("Remove {}", body.body.name), Glyph::Cancel)
                            .on_press(move |s: &mut State| {
                                if let Some(tab) = s.tabs.get_mut(id) {
                                    remove(tab, &remove_id);
                                }
                            })
                            .button
                            .build(kit)
                            .key(format!("model-{call}-remove-{}", body.binding))
                    })),
            );
        }
    }
    list = list.child(
        action(
            if draft.keep {
                "Keep Removed: On"
            } else {
                "Keep Removed: Off"
            },
            Glyph::Split,
        )
        .expanded(draft.keep)
        .on_press(move |s: &mut State| {
            if let Some(tab) = s.tabs.get_mut(id) {
                change(tab, |draft| draft.keep = !draft.keep);
            }
        })
        .build(kit, &format!("model-{call}-keep")),
    );
    if let Some(error) = &draft.error {
        list = list.child(
            text(error.clone())
                .wrap()
                .max_w(190.)
                .color(kit.c.text_muted),
        );
    } else if draft.preview.is_some() {
        list = list.child(
            text(if op == model::SolidOperation::Subtract {
                "Cut preview"
            } else {
                "Intersection preview"
            })
            .color(kit.c.text_muted)
            .key(format!("model-{call}-preview")),
        );
    } else if !draft.targets.is_empty() && !draft.cutters.is_empty() {
        list = list.child(text("Preparing preview…").color(kit.c.text_muted));
    }
    list.child(
        action(format!("Apply {}", op.label()), glyph(op))
            .disabled(draft.preview.is_none())
            .on_press(|state: &mut State, tx: &mut Tx| {
                apply(state, tx);
            })
            .build(kit, &format!("model-{call}-apply")),
    )
}

pub fn overlay(tab: &Tab, kit: &Kit, size: [f32; 2]) -> Option<El> {
    let draft = current(tab)?;
    let call = draft.op.call();
    let projection = Projection::current(tab, size);
    let tab_id = tab.id;
    let markers = draft
        .targets
        .iter()
        .map(|id| (id, "+"))
        .chain(draft.cutters.iter().map(|id| (id, "−")))
        .filter_map(|(id, glyph)| {
            let mesh = &tab.preview.bodies.iter().find(|(body, _)| body == id)?.1;
            let point = draft
                .anchors
                .get(id)
                .copied()
                .unwrap_or_else(|| crate::preview::bounds(mesh).center);
            let [x, y] = projection.screen(point);
            (x >= 0. && x < size[0] && y >= 0. && y < size[1]).then(|| {
                let body = id.clone();
                row()
                    .size(26., 26.)
                    .items_center()
                    .justify_center()
                    .radius(13.)
                    .fill(kit.c.layer_01)
                    .border(1., kit.c.text_muted)
                    .key(format!("model-{call}-marker-{id}"))
                    .pin(Some(x - 13.), Some(y - 13.), None, None)
                    .role("button")
                    .label(if glyph == "+" {
                        "Switch target to cutter"
                    } else {
                        "Switch cutter to target"
                    })
                    .focusable(true)
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if let Some(tab) = state.tabs.get_mut(tab_id) {
                            pick(tab, &body);
                            tx.focus("preview-surface", false);
                        }
                    })
                    .child(text(glyph).font(type_::BODY).color(kit.c.text_base))
            })
        });
    Some(
        col()
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .children(markers),
    )
}
