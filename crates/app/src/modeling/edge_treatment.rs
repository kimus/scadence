use super::*;

pub(super) struct Draft {
    kind: model::EdgeTreatment,
    revision: crate::document::Revision,
    body: String,
    edges: Vec<model::BoxEdge>,
    amount: TextEdit,
    corner_error: Option<String>,
    error: Option<String>,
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
    let Some((id, edges)) = solid_selection::box_edges(tab) else {
        return;
    };
    let Some(size) = tab.preview.solids.get(id).and_then(|mesh| mesh.box_size()) else {
        return;
    };
    let value = size.into_iter().fold(8., f64::min) / 4.;
    let mut amount = TextEdit::new(value.to_string());
    amount.set_selection(0, amount.text.len());
    let corner_error = if kind == model::EdgeTreatment::Fillet {
        model::fillet_corners(&edges).err()
    } else {
        None
    };
    tab.model_ui.edge_treatment = Some(Draft {
        kind,
        revision: tab.document.revision(),
        body: id.into(),
        edges,
        amount,
        corner_error,
        error: None,
    });
    tx.focus_when_shown(format!("{}-{}", kind.call(), kind.field_key()), true);
}

pub(super) fn cancel(tab: &mut Tab) -> bool {
    tab.model_ui.edge_treatment.take().is_some()
}

pub fn apply(state: &mut State, tx: &mut Tx) -> bool {
    let Some(tab) = state.tabs.active_mut() else {
        return false;
    };
    let Some(draft) = current(tab) else {
        return false;
    };
    if draft.corner_error.is_some() {
        return true;
    }
    let kind = draft.kind;
    let value = draft.amount.text.trim().parse::<f64>().ok();
    let Some(size) = tab
        .preview
        .solids
        .get(&draft.body)
        .and_then(|mesh| mesh.box_size())
    else {
        return false;
    };
    let Some(value) = value.filter(|value| draft.edges.iter().all(|edge| edge.fits(*value, size)))
    else {
        tab.model_ui.edge_treatment.as_mut().unwrap().error = Some(kind.limit_message());
        return true;
    };
    let source = &tab.document.edit.text;
    let Ok(model) = model::read(source) else {
        return false;
    };
    let Some(target) = model
        .feature(&draft.body)
        .filter(|feature| feature.has_box_faces() && !feature.body.hidden)
    else {
        return false;
    };
    let output = model.next_body();
    let (range, before, after) = model.declaration_site(source);
    let leading = if range.start != 0 && !source[..range.start].ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let target = &target.binding;
    let edges = draft
        .edges
        .iter()
        .map(|edge| edge.reference(target))
        .collect::<Vec<_>>()
        .join(", ");
    let statement = format!(
        "{leading}{before}const {output} = {}({target}, {{ edges: [{edges}], {}: {value} }});\n{after}",
        kind.call(),
        kind.field_key()
    );
    tab.document.edit.undo_group(|edit| {
        edit.set_selection(range.start, range.end);
        edit.insert_user(&statement);
    });
    cancel(tab);
    solid_selection::clear(tab);
    solid_selection::clear_hover(tab);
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
                        .disabled(draft.corner_error.is_some())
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
