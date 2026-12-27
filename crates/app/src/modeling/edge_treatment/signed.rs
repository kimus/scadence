use crate::{render::DraftMesh, solid_mesh::Geometry};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use super::*;

pub(super) struct Signed {
    anchor: [f64; 3],
    outward: [f64; 3],
    pub(super) signature: Option<(model::EdgeTreatment, String)>,
    token: u64,
    prepared: Option<Prepared>,
    mesh: Option<(u64, DraftMesh)>,
    pub(super) waiting: bool,
}

impl Signed {
    pub(super) fn new(anchor: [f64; 3], outward: [f64; 3]) -> Self {
        Self {
            anchor,
            outward,
            signature: None,
            token: 0,
            prepared: None,
            mesh: None,
            waiting: false,
        }
    }

    pub(super) fn ready(&self) -> bool {
        self.mesh
            .as_ref()
            .is_some_and(|(version, _)| *version == self.token)
    }
}

pub fn refresh(tab: &mut Tab) {
    let Some(draft) = current(tab) else {
        return;
    };
    let Some(signed) = &draft.signed else {
        return;
    };
    let signature = (draft.kind, draft.amount.text.clone());
    if signed.signature.as_ref() == Some(&signature) {
        return;
    }
    let prepared = prepare(tab, draft);
    let draft = tab.model_ui.edge_treatment.as_mut().unwrap();
    let signed = draft.signed.as_mut().unwrap();
    static TOKEN: AtomicU64 = AtomicU64::new(1);
    signed.token = TOKEN.fetch_add(1, Ordering::Relaxed);
    signed.signature = Some(signature);
    draft.error = if draft.amount.text == "0" && !matches!(draft.selection, Selection::Edit { .. })
    {
        None
    } else {
        prepared.as_ref().err().cloned()
    };
    signed.prepared = prepared.ok();
}

pub(super) fn selection_changed(tab: &mut Tab) {
    let axis = solid_selection::treatment_axis(tab);
    if let Some(signed) = tab
        .model_ui
        .edge_treatment
        .as_mut()
        .and_then(|draft| draft.signed.as_mut())
    {
        if let Some((anchor, outward)) = axis {
            signed.anchor = anchor;
            signed.outward = outward;
        }
        signed.signature = None;
        // Reject any previous worker result immediately, even at the same distance.
        refresh(tab);
    }
}

pub fn preview_token(tab: &Tab) -> Option<u64> {
    let signed = current(tab)?.signed.as_ref()?;
    signed.prepared.as_ref().map(|_| signed.token)
}

pub fn candidate(tab: &Tab) -> Option<String> {
    let prepared = current(tab)?.signed.as_ref()?.prepared.as_ref()?;
    let mut source = tab.document.edit.text.clone();
    source.replace_range(prepared.range.clone(), &prepared.statement);
    Some(source)
}

pub fn preview_body(tab: &Tab) -> Option<(&str, bool)> {
    let draft = current(tab)?;
    let rounded = (draft.kind == model::EdgeTreatment::Fillet
        && matches!(draft.selection, Selection::Box(_)))
        || tab.model_ui.filleted_bodies.contains(&draft.body);
    Some((&draft.body, rounded))
}

pub fn publish(
    tab: &mut Tab,
    token: u64,
    result: Result<scadence_openscad::Rendered, String>,
    geometry: Option<Arc<Geometry>>,
) {
    if preview_token(tab) != Some(token) {
        return;
    }
    let draft = tab.model_ui.edge_treatment.as_mut().unwrap();
    let signed = draft.signed.as_mut().unwrap();
    let output = match &draft.selection {
        Selection::Edit { binding, .. } => Some(binding),
        _ => signed.prepared.as_ref().and_then(|p| p.output.as_ref()),
    };
    let result = result.and_then(|render| {
        if let Some(issue) = output.and_then(|id| render.step_issues.get(id)) {
            return Err(issue.message.clone());
        }
        if !render.diagnostics.is_empty() {
            return Err(render.diagnostics);
        }
        render
            .bodies
            .into_iter()
            .find(|(id, mesh)| id == &draft.body && !mesh.is_empty())
            .zip(geometry)
            .map(|((_, mesh), geometry)| DraftMesh {
                mesh: Arc::new(mesh),
                geometry,
            })
            .ok_or_else(|| "No preview for this edge treatment".into())
    });
    signed.waiting = false;
    match result {
        Ok(mesh) => {
            signed.mesh = Some((token, mesh));
            draft.error = None;
        }
        Err(message) => {
            draft.error = Some(message);
        }
    }
}

pub fn mesh(tab: &Tab) -> Option<&DraftMesh> {
    let draft = current(tab)?;
    if draft.amount.text.trim().parse::<f64>().ok() == Some(0.) {
        return None;
    }
    draft.signed.as_ref()?.mesh.as_ref().map(|(_, mesh)| mesh)
}

pub fn replaces_body(tab: &Tab, id: &str) -> bool {
    mesh(tab).is_some() && current(tab).is_some_and(|draft| draft.body == id)
}

pub(super) fn handle_origin(
    projection: Projection,
    anchor: [f64; 3],
    [ux, uy]: [f32; 2],
) -> [f32; 2] {
    let [x, y] = projection.screen(anchor);
    [x + 22. * ux, y + 22. * uy]
}

pub(super) fn axis(signed: &Signed) -> ([f64; 3], [f64; 3]) {
    (signed.anchor, signed.outward)
}

pub(super) fn overlay(tab: &Tab, size: [f32; 2]) -> Option<El> {
    let (anchor, outward, editing) = if let Some(draft) = current(tab) {
        let drag = draft.signed.as_ref()?;
        let editing = matches!(draft.selection, Selection::Edit { .. }).then_some(draft.kind);
        if editing.is_none() && !solid_selection::has_edges(tab, &draft.body) {
            return None;
        }
        (drag.anchor, drag.outward, editing)
    } else {
        if !solid_selection::idle(tab) {
            return None;
        }
        if let Some((anchor, direction)) = solid_selection::treatment_face_axis(tab) {
            let model = model::read(&tab.document.edit.text).ok()?;
            let (_, kind, span) = editable(tab, &model)?;
            // Expressions remain editable in History; don't turn them into a
            // guessed starting radius when the user grabs a drag handle.
            let value = tab.document.edit.text[span].trim().parse::<f64>().ok()?;
            if !value.is_finite() || value <= 0. {
                return None;
            }
            (anchor, direction, Some(kind))
        } else {
            let (anchor, outward) = solid_selection::treatment_axis(tab)?;
            let model = model::read(&tab.document.edit.text).ok()?;
            if solid_selection::box_edges(tab).is_none()
                && solid_selection::opening_batch(tab).is_none()
                && solid_selection::selected_straight_seams(tab).is_none()
                && !solid_selection::rim_pick(tab, &model).is_some_and(|rim| rim.can_treat())
            {
                return None;
            }
            (anchor, outward, None)
        }
    };
    let projection = Projection::current(tab, size);
    let (delta, rate) = if editing.is_some() {
        projection.drag_axis(anchor, outward)
    } else {
        projection.screen_axis(anchor, outward)
    };
    let px = delta[0].hypot(delta[1]);
    if px < 0.1 {
        return None;
    }
    let [ux, uy] = delta.map(|v| (v / px) as f32);
    let origin = handle_origin(projection, anchor, [ux, uy]);
    if !(16. ..=size[0] - 16.).contains(&origin[0]) || !(16. ..=size[1] - 16.).contains(&origin[1])
    {
        return None;
    }
    let aligned = |u, v| [16. + ux * u - uy * v, 16. + uy * u + ux * v];
    let ink = rune::Color::srgb(0xbdeeff);
    let shade = rune::Color::srgb(0x10212c);
    let shape = Shape::new()
        .stroke(vec![aligned(-9., 0.), aligned(9., 0.)], 5., shade)
        .stroke(vec![aligned(-9., 0.), aligned(9., 0.)], 2., ink)
        .fill(
            vec![aligned(12., 0.), aligned(4., -5.), aligned(4., 5.)],
            ink,
        )
        .fill(
            vec![aligned(-12., 0.), aligned(-4., -5.), aligned(-4., 5.)],
            ink,
        );
    let id = tab.id;
    Some(
        col()
            .size(32., 32.)
            .pin(Some(origin[0] - 16.), Some(origin[1] - 16.), None, None)
            .hit()
            .focusable(true)
            .label(editing.map_or_else(
                || "Pull to fillet; push to chamfer".into(),
                |kind| format!("Drag to edit {}", kind.label()),
            ))
            .cursor(if ux.abs() > uy.abs() {
                rune::Cursor::ResizeEw
            } else {
                rune::Cursor::ResizeNs
            })
            .key("model-edge-treatment-handle")
            .child(canvas(shape).size(32., 32.).inert())
            .on_drag(move |s: &mut State, d, tx| {
                let Some(tab) = s.tabs.get_mut(id) else {
                    return;
                };
                if d.cancelled || d.escaped {
                    cancel(tab);
                    return;
                }
                if d.phase == Phase::Down {
                    if current(tab).is_none() {
                        if editing.is_some() {
                            start_edit(tab, Some((anchor, outward)), tx);
                        } else {
                            start(tab, model::EdgeTreatment::Fillet, tx);
                            if let Some(draft) = &mut tab.model_ui.edge_treatment {
                                draft.amount = TextEdit::new("0");
                                draft.signed = Some(Signed::new(anchor, outward));
                            }
                        }
                    }
                    if let Some(draft) = current(tab) {
                        let amount = draft.amount.text.parse::<f32>().unwrap_or(0.);
                        d.data_xy[0] =
                            if editing.is_some() || draft.kind == model::EdgeTreatment::Fillet {
                                amount
                            } else {
                                -amount
                            };
                    }
                    return;
                }
                if !current(tab).is_some_and(|d| d.signed.is_some()) {
                    return;
                }
                let initial = f64::from(d.data_xy[0]);
                let screen = initial / (1. + rate * initial)
                    + (f64::from(d.dx) * delta[0] + f64::from(d.dy) * delta[1]) / (px * px);
                let inverse = 1. - rate * screen;
                if inverse <= 1e-6 {
                    return;
                }
                let draft = tab.model_ui.edge_treatment.as_mut().unwrap();
                if editing.is_some() {
                    let delta = snapping::quantize(screen / inverse - initial, 0.01);
                    if delta == 0.
                        && draft.amount.text.trim().parse::<f32>().ok() == Some(d.data_xy[0])
                    {
                        return;
                    }
                    let amount = ((initial + delta).max(0.) * 1_000_000.).round() / 1_000_000.;
                    draft.amount = TextEdit::new(amount.to_string());
                    tx.wake_after(std::time::Duration::ZERO);
                    return;
                }
                let amount = snapping::quantize(screen / inverse, 0.01);
                let kind = if amount < 0. {
                    model::EdgeTreatment::Chamfer
                } else {
                    model::EdgeTreatment::Fillet
                };
                if draft.kind != kind {
                    draft.kind = kind;
                    draft.corner_error = match &draft.selection {
                        Selection::Box(edges) if kind == model::EdgeTreatment::Fillet => {
                            model::fillet_corners(edges).err()
                        }
                        _ => None,
                    };
                }
                draft.amount = TextEdit::new(if amount == 0. {
                    "0".into()
                } else {
                    format!("{:.2}", amount.abs())
                });
                tx.wake_after(std::time::Duration::ZERO);
            }),
    )
}
