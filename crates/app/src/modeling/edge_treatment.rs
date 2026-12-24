use super::*;

mod signed;
pub use signed::{candidate, mesh, overlay, preview_token, publish, refresh, replaces_body};

enum Selection {
    Box(Vec<model::BoxEdge>),
    Rim(Vec<model::SlotRim>),
    Seam(Vec<model::StraightSeam>),
    Edit(std::ops::Range<usize>),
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

pub(super) fn current(tab: &Tab) -> Option<&Draft> {
    tab.model_ui
        .edge_treatment
        .as_ref()
        .filter(|draft| draft.revision == tab.document.revision())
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
                        Selection::Rim(
                            rim.slot
                                .map(|slot| {
                                    let mut lip = slot.clone();
                                    lip.reference.end = rim.slot_end;
                                    lip
                                })
                                .into_iter()
                                .collect(),
                        ),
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
    tab.model_ui.edge_treatment = Some(Draft {
        kind,
        revision: tab.document.revision(),
        body: id.into(),
        selection,
        amount,
        corner_error,
        error: None,
        signed: None,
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
        selection: Selection::Edit(span),
        amount,
        corner_error: None,
        error: None,
        signed: None,
    });
    tx.focus_when_shown(format!("{}-{}", kind.call(), kind.field_key()), true);
}

pub(super) fn cancel(tab: &mut Tab) -> bool {
    tab.model_ui.edge_treatment.take().is_some()
}

#[derive(Clone)]
struct Prepared {
    range: std::ops::Range<usize>,
    statement: String,
    output: Option<String>,
}

fn prepare(tab: &Tab, draft: &Draft) -> Result<Prepared, String> {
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
                Selection::Seam(seams) => seams.iter().all(|seam| value < seam.limit),
                Selection::Edit(_) => true,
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
    if let Selection::Edit(span) = &draft.selection {
        return Ok(Prepared {
            range: span.clone(),
            statement: value.to_string(),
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
                Selection::Seam(_) => true,
                Selection::Edit(_) => unreachable!(),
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
        Selection::Edit(_) => unreachable!(),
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
        && (signed.mesh.is_none()
            || signed
                .signature
                .as_ref()
                .is_none_or(|(kind, text)| *kind != draft.kind || text != &draft.amount.text))
    {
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

pub(super) fn controls(tab: &Tab, kit: &Kit, draft: &Draft) -> El {
    let id = tab.id;
    let theme = tok::theme(true);
    let kind = draft.kind;
    let call = kind.call();
    let label = format!("{} {}", kind.label(), kind.field());
    let input = TextInput::new(&draft.amount)
        .label(&label)
        .on_edit_opt(move |state: &mut State| {
            let tab = state.tabs.active_mut().filter(|tab| tab.id == id)?;
            current(tab)?;
            Some(&mut tab.model_ui.edge_treatment.as_mut()?.amount)
        })
        .on_submit(|state: &mut State, tx: &mut Tx| {
            apply(state, tx);
        })
        .build(kit)
        .w_full()
        .key(format!("{call}-{}", kind.field_key()));
    let panel = col()
        .w(196.)
        .padding(10.)
        .gap(6.)
        .radius(8.)
        .fill(kit.c.layer_01)
        .hit()
        .child(text(label).font(type_::BODY).color(theme.text))
        .child(input)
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
        )
        .child(
            row()
                .gap(4.)
                .child(
                    Button::new("Apply")
                        .disabled(
                            draft.corner_error.is_some()
                                || draft
                                    .signed
                                    .as_ref()
                                    .is_some_and(|signed| signed.mesh.is_none()),
                        )
                        .on_press(|state: &mut State, tx: &mut Tx| {
                            apply(state, tx);
                        })
                        .build(kit)
                        .key(format!("{call}-apply")),
                )
                .child(
                    Button::new("Cancel")
                        .on_press(move |state: &mut State| {
                            if let Some(tab) = state.tabs.get_mut(id) {
                                cancel(tab);
                            }
                        })
                        .build(kit)
                        .key(format!("{call}-cancel")),
                ),
        );
    kit.elevate(panel, &kit.elevation.floating)
}
