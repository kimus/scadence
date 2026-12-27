use super::*;

mod signed;
pub use signed::{candidate, mesh, preview_body, preview_token, publish, refresh, replaces_body};

enum Selection {
    Box(Vec<model::BoxEdge>),
    Rim(Vec<model::SlotRim>),
    PlanarRim(model::PlanarRim),
    Seam(Vec<model::StraightSeam>),
    Edit {
        span: std::ops::Range<usize>,
        binding: String,
    },
}

pub(super) struct Draft {
    kind: model::EdgeTreatment,
    revision: crate::document::Revision,
    body: String,
    selection: Selection,
    amount: TextEdit,
    corner_error: Option<String>,
    error: Option<String>,
    signed: Option<signed::Signed>,
}

pub(crate) fn replay_tool(tab: &mut Tab, feature: &model::Feature, target: &model::Feature) {
    let (kind, span) = match &feature.geometry {
        model::Geometry::EdgeTreatment { kind, amount, .. }
        | model::Geometry::SeamTreatment { kind, amount, .. }
        | model::Geometry::RimTreatment { kind, amount, .. } => (*kind, amount.clone()),
        _ => return,
    };
    tab.model_ui.edge_treatment = Some(Draft {
        kind,
        revision: tab.document.revision(),
        body: target.body.id.clone(),
        amount: TextEdit::new(&tab.document.edit.text[span.clone()]),
        selection: Selection::Edit {
            span,
            binding: feature.binding.clone(),
        },
        corner_error: None,
        error: None,
        signed: None,
    });
}

pub(super) fn current(tab: &Tab) -> Option<&Draft> {
    tab.model_ui
        .edge_treatment
        .as_ref()
        .filter(|draft| draft.revision == tab.document.revision())
}

pub fn edited_binding(tab: &Tab) -> Option<&str> {
    let Selection::Edit { binding, .. } = &current(tab)?.selection else {
        return None;
    };
    Some(binding)
}

pub fn active(tab: &Tab) -> bool {
    current(tab).is_some()
}

pub(super) fn start(tab: &mut Tab, kind: model::EdgeTreatment, tx: &mut Tx) {
    if !solid_selection::idle(tab) {
        return;
    }
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some((id, selection)) = solid_selection::box_edges(tab)
        .map(|(id, edges)| (id, Selection::Box(edges)))
        .or_else(|| {
            solid_selection::opening_batch(tab)
                .map(|(id, batch)| (id, Selection::Rim(batch.to_vec())))
        })
        .or_else(|| {
            solid_selection::rim_pick(tab, &model)
                .filter(|rim| rim.can_treat())
                .map(|rim| {
                    (
                        rim.id,
                        if let Some(planar) = rim.planar {
                            Selection::PlanarRim(planar)
                        } else {
                            Selection::Rim(
                                rim.slot
                                    .map(|slot| {
                                        let mut lip = slot.clone();
                                        lip.reference.end = rim.slot_end;
                                        lip
                                    })
                                    .into_iter()
                                    .collect(),
                            )
                        },
                    )
                })
        })
        .or_else(|| {
            solid_selection::selected_straight_seams(tab)
                .map(|(id, seams)| (id, Selection::Seam(seams)))
        })
    else {
        return;
    };
    let Some(size) = tab.preview.solids.get(id).and_then(|mesh| mesh.box_size()) else {
        return;
    };
    let default_limit = match &selection {
        Selection::Seam(seams) => seams.iter().map(|seam| seam.limit).fold(8., f64::min),
        Selection::Rim(slots) => slots.iter().map(|slot| 4. * slot.radius).fold(8., f64::min),
        _ => 8.,
    };
    let value = size.into_iter().fold(default_limit, f64::min) / 4.;
    let mut amount = TextEdit::new(value.to_string());
    amount.set_selection(0, amount.text.len());
    let corner_error = match &selection {
        Selection::Box(edges) if kind == model::EdgeTreatment::Fillet => {
            model::fillet_corners(edges).err()
        }
        _ => None,
    };
    let signed = if matches!(selection, Selection::PlanarRim(_)) {
        let Some((anchor, outward)) = solid_selection::treatment_axis(tab) else {
            return;
        };
        Some(signed::Signed::new(anchor, outward))
    } else {
        None
    };
    tab.model_ui.edge_treatment = Some(Draft {
        kind,
        revision: tab.document.revision(),
        body: id.into(),
        selection,
        amount,
        corner_error,
        error: None,
        signed,
    });
    tx.focus_when_shown(format!("{}-{}", kind.call(), kind.field_key()), true);
}

pub(super) fn editable<'a>(
    tab: &Tab,
    model: &'a model::Model,
) -> Option<(
    &'a model::Feature,
    model::EdgeTreatment,
    std::ops::Range<usize>,
)> {
    let (owner, patch) = solid_selection::selected_solid_owner(tab)?;
    let feature = if patch.is_some() {
        model.by_binding(solid_selection::selected_treatment_face(tab)?)?
    } else {
        model.feature(owner)?
    };
    match &feature.geometry {
        model::Geometry::EdgeTreatment { kind, amount, .. }
        | model::Geometry::SeamTreatment { kind, amount, .. }
        | model::Geometry::RimTreatment { kind, amount, .. } => {
            Some((feature, *kind, amount.clone()))
        }
        _ => None,
    }
}

pub(super) fn edit_selected(tab: &mut Tab, tx: &mut Tx) {
    start_edit(tab, None, tx);
}

fn start_edit(tab: &mut Tab, axis: Option<([f64; 3], [f64; 3])>, tx: &mut Tx) {
    if !solid_selection::idle(tab) {
        return;
    }
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some((feature, kind, span)) = editable(tab, &model) else {
        return;
    };
    let mut amount = TextEdit::new(&tab.document.edit.text[span.clone()]);
    amount.set_selection(0, amount.text.len());
    tab.model_ui.edge_treatment = Some(Draft {
        kind,
        revision: tab.document.revision(),
        body: feature.body.id.clone(),
        selection: Selection::Edit {
            span,
            binding: feature.binding.clone(),
        },
        amount,
        corner_error: None,
        error: None,
        signed: axis.map(|(anchor, direction)| signed::Signed::new(anchor, direction)),
    });
    tx.focus_when_shown(format!("{}-{}", kind.call(), kind.field_key()), true);
}

pub(super) fn cancel(tab: &mut Tab) -> bool {
    tab.model_ui.edge_treatment.take().is_some()
}

pub(super) fn can_repick(tab: &Tab, id: &str, edge: solid_selection::Edge) -> bool {
    let Some(draft) = current(tab).filter(|draft| draft.body == id) else {
        return false;
    };
    match (&draft.selection, edge) {
        (Selection::Box(_), solid_selection::Edge::Box(_)) => true,
        (Selection::Seam(seams), solid_selection::Edge::Seam(edge)) => {
            solid_selection::straight_seam(tab, id, edge).is_some_and(|candidate| {
                seams.len() < 64
                    || seams
                        .iter()
                        .any(|seam| seam.reference == candidate.reference)
            })
        }
        _ => false,
    }
}

pub(super) fn repick(tab: &mut Tab, id: &str, edge: solid_selection::Edge, added: bool) {
    let seam = match edge {
        solid_selection::Edge::Seam(index) => {
            solid_selection::straight_seam(tab, id, index).cloned()
        }
        _ => None,
    };
    let Some(draft) = &mut tab.model_ui.edge_treatment else {
        return;
    };
    match (&mut draft.selection, edge) {
        (Selection::Box(edges), solid_selection::Edge::Box(edge)) => {
            if added {
                edges.push(edge);
            } else {
                edges.retain(|e| *e != edge);
            }
            draft.corner_error = if draft.kind == model::EdgeTreatment::Fillet {
                model::fillet_corners(edges).err()
            } else {
                None
            };
        }
        (Selection::Seam(seams), solid_selection::Edge::Seam(_)) => {
            let Some(seam) = seam else {
                return;
            };
            if added {
                if !seams.iter().any(|s| s.reference == seam.reference) {
                    seams.push(seam);
                }
            } else {
                seams.retain(|s| s.reference != seam.reference);
            }
        }
        _ => return,
    }
    draft.error = None;
    signed::selection_changed(tab);
}

#[derive(Clone)]
struct Prepared {
    range: std::ops::Range<usize>,
    statement: String,
    output: Option<String>,
}

fn prepare(tab: &Tab, draft: &Draft) -> Result<Prepared, String> {
    if matches!(&draft.selection, Selection::Box(edges) if edges.is_empty())
        || matches!(&draft.selection, Selection::Seam(edges) if edges.is_empty())
    {
        return Err("Select at least one edge".into());
    }
    if let Some(error) = &draft.corner_error {
        return Err(error.clone());
    }
    let kind = draft.kind;
    let value = draft.amount.text.trim().parse::<f64>().ok();
    let Some(size) = tab
        .preview
        .solids
        .get(&draft.body)
        .and_then(|mesh| mesh.box_size())
    else {
        return Err("The selected body is no longer available".into());
    };
    let Some(value) = value.filter(|&value| {
        value.is_finite()
            && value > 0.
            && match &draft.selection {
                Selection::Box(edges) => edges.iter().all(|edge| edge.fits(value, size)),
                Selection::Rim(slots) => {
                    value < size[2] && slots.iter().all(|slot| value < slot.radius)
                }
                Selection::PlanarRim(rim) => value < size[rim.face.orientation().0],
                Selection::Seam(seams) => seams.iter().all(|seam| value < seam.limit),
                Selection::Edit { .. } => true,
            }
    }) else {
        let message = if !matches!(draft.selection, Selection::Box(_)) {
            format!(
                "{} must be positive and smaller than the available setback",
                kind.field()
            )
        } else {
            kind.limit_message()
        };
        return Err(message);
    };
    if let Selection::Edit { span, .. } = &draft.selection {
        return Ok(Prepared {
            range: span.clone(),
            statement: draft.amount.text.trim().to_owned(),
            output: None,
        });
    }
    let source = &tab.document.edit.text;
    let model = model::read(source)?;
    let Some(target) = model.feature(&draft.body).filter(|feature| {
        !feature.body.hidden
            && match draft.selection {
                Selection::Box(_) => feature.has_box_faces(),
                Selection::Rim(ref slots) => {
                    !slots.is_empty() || model::top_rim_blank(&model, feature).is_some()
                }
                Selection::Seam(_) | Selection::PlanarRim(_) => true,
                Selection::Edit { .. } => unreachable!(),
            }
    }) else {
        return Err("The selected body is no longer editable".into());
    };
    let output = model.next_body();
    let (range, before, after) = model.declaration_site(source);
    let leading = if range.start != 0 && !source[..range.start].ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let target = &target.binding;
    let selection = match &draft.selection {
        Selection::Box(edges) => {
            let edges = edges
                .iter()
                .map(|edge| edge.reference(target))
                .collect::<Vec<_>>()
                .join(", ");
            format!("edges: [{edges}]")
        }
        Selection::Rim(slots) => match slots.as_slice() {
            [] => "rim: \"top\"".into(),
            [slot] => format!("rim: {}", slot.reference.source()),
            many => format!(
                "rims: [{}]",
                many.iter()
                    .map(|slot| slot.reference.source())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        },
        Selection::PlanarRim(rim) => format!("rim: {}", rim.source()),
        Selection::Seam(seams) => match seams.as_slice() {
            [one] => format!("seam: {}", one.reference.source()),
            many => format!(
                "seams: [{}]",
                many.iter()
                    .map(|s| s.reference.source())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        },
        Selection::Edit { .. } => unreachable!(),
    };
    let statement = format!(
        "{leading}{before}const {output} = {}({target}, {{ {selection}, {}: {value} }});\n{after}",
        kind.call(),
        kind.field_key()
    );
    Ok(Prepared {
        range,
        statement,
        output: Some(output),
    })
}

pub fn apply(state: &mut State, tx: &mut Tx) -> bool {
    let Some(tab) = state.tabs.active_mut() else {
        return false;
    };
    let Some(draft) = current(tab) else {
        return false;
    };
    let prepared = match prepare(tab, draft) {
        Ok(prepared) => prepared,
        Err(message) => {
            tab.model_ui.edge_treatment.as_mut().unwrap().error = Some(message);
            return true;
        }
    };
    if let Some(signed) = &draft.signed
        && (!signed.ready()
            || signed
                .signature
                .as_ref()
                .is_none_or(|(kind, text)| *kind != draft.kind || text != &draft.amount.text))
    {
        tab.model_ui
            .edge_treatment
            .as_mut()
            .unwrap()
            .signed
            .as_mut()
            .unwrap()
            .waiting = true;
        return true;
    }
    let editing = prepared.output.is_none();
    if tab.document.edit.text[prepared.range.clone()] != prepared.statement {
        tab.document.edit.undo_group(|edit| {
            edit.set_selection(prepared.range.start, prepared.range.end);
            edit.insert_user(&prepared.statement);
        });
    }
    cancel(tab);
    if !editing {
        solid_selection::clear(tab);
        solid_selection::clear_hover(tab);
    }
    tx.blur();
    files::sync_title(state, tx);
    true
}

const PANEL_WIDTH: f32 = 170.;

pub(super) fn floating_axis(tab: &Tab) -> Option<([f64; 3], [f64; 3])> {
    let draft = current(tab)?;
    if !matches!(draft.selection, Selection::Edit { .. })
        && !solid_selection::has_edges(tab, &draft.body)
    {
        return None;
    }
    draft
        .signed
        .as_ref()
        .map(signed::axis)
        .or_else(|| solid_selection::treatment_axis(tab))
}

pub fn overlay(tab: &Tab, kit: &Kit, size: [f32; 2]) -> Option<El> {
    let handle = signed::overlay(tab, size);
    let panel = current(tab)
        .zip(floating_axis(tab))
        .map(|(draft, (anchor, outward))| {
            let projection = Projection::current(tab, size);
            let (delta, _) = if matches!(draft.selection, Selection::Edit { .. }) {
                projection.drag_axis(anchor, outward)
            } else {
                projection.screen_axis(anchor, outward)
            };
            let length = delta[0].hypot(delta[1]);
            let direction = if length < 0.1 {
                [0., 0.]
            } else {
                delta.map(|v| (v / length) as f32)
            };
            let tip = signed::handle_origin(projection, anchor, direction);
            let [x, y] = tool_panel_position(tip, size, [PANEL_WIDTH, 124.]);
            controls(tab, kit, draft).pin(Some(x), Some(y), None, None)
        });
    if handle.is_none() && panel.is_none() {
        return None;
    }
    Some(
        col()
            .key("edge-treatment-overlay")
            .pin(Some(0.), Some(0.), None, None)
            .size(size[0], size[1])
            .children(handle)
            .children(panel),
    )
}

pub(super) fn controls(tab: &Tab, kit: &Kit, draft: &Draft) -> El {
    let id = tab.id;
    let theme = tok::theme(true);
    let kind = draft.kind;
    let call = kind.call();
    let key = format!("{call}-{}", kind.field_key());
    let label = format!("{} {}", kind.label(), kind.field());
    let next = [-0.1, 0.1].map(|delta| {
        let current = draft.amount.text.trim().parse::<f64>().ok()?;
        let next = ((current + delta) * 1_000_000.).round() / 1_000_000.;
        (next.is_finite() && next > 0. && next != current).then_some(next)
    });
    let field = TextInput::new(&draft.amount)
        .label(&label)
        .on_edit_opt(move |state: &mut State| {
            let tab = state.tabs.active_mut().filter(|tab| tab.id == id)?;
            current(tab)?;
            Some(&mut tab.model_ui.edge_treatment.as_mut()?.amount)
        })
        .on_submit(|state: &mut State, tx: &mut Tx| {
            apply(state, tx);
        });
    let input = parameters::stepped_input(
        field,
        kit,
        &label,
        &key,
        next,
        move |s: &mut State, tx: &mut Tx, value: f64| {
            if let Some(tab) = s.tabs.get_mut(id)
                && let Some(draft) = tab.model_ui.edge_treatment.as_mut()
            {
                draft.amount = TextEdit::new(value.to_string());
                tx.wake_after(std::time::Duration::ZERO);
            }
        },
    )
    .build(kit)
    .w(134.)
    .key(key);
    let panel = col()
        .key("model-edge-treatment-controls")
        .w(PANEL_WIDTH)
        .padding(6.)
        .gap(4.)
        .radius(6.)
        .fill(kit.c.layer_01)
        .hit()
        .child(text(label).font(type_::LABEL).color(theme.text_secondary))
        .child(
            row()
                .gap(4.)
                .items_center()
                .child(input)
                .child(text("mm").font(type_::BODY).color(theme.text_secondary)),
        )
        .children(
            draft
                .signed
                .as_ref()
                .filter(|signed| {
                    signed.waiting && draft.error.is_none() && draft.corner_error.is_none()
                })
                .map(|_| {
                    text("Wait for the current preview, then confirm.")
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .wrap()
                        .key("edge-preview-waiting")
                }),
        )
        .children(
            draft
                .corner_error
                .as_ref()
                .or(draft.error.as_ref())
                .map(|error| {
                    text(error)
                        .font(type_::LABEL)
                        .color(kit.c.danger.fg)
                        .wrap()
                        .key(format!("{call}-error"))
                }),
        );
    kit.elevate(panel, &kit.elevation.floating)
}
