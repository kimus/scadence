use std::collections::BTreeMap;

use super::*;
use crate::{document::Revision, tabs::TabId};

#[derive(Default)]
pub struct Parameters {
    pub open: bool,
    drafts: BTreeMap<String, Draft>,
}

struct Draft {
    revision: Revision,
    text: TextEdit,
    error: Option<String>,
}

pub fn discard(tab: &mut Tab) -> bool {
    !std::mem::take(&mut tab.model_ui.parameters.drafts).is_empty()
}

pub fn toggle(tab: &mut Tab) {
    tab.model_ui.parameters.open = !tab.model_ui.parameters.open;
    if tab.model_ui.parameters.open {
        tab.model_ui.history = false;
    } else {
        discard(tab);
    }
}

fn commit(state: &mut State, id: TabId, binding: &str, tx: &mut Tx) -> bool {
    let Some(tab) = state.tabs.active_mut().filter(|tab| tab.id == id) else {
        return false;
    };
    let revision = tab.document.revision();
    let Some(mut draft) = tab.model_ui.parameters.drafts.remove(binding) else {
        return true;
    };
    if draft.revision != revision {
        return true;
    }
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return true;
    };
    let Some(parameter) = model
        .exposed_parameters
        .iter()
        .find(|p| p.binding == binding)
    else {
        return true;
    };
    match parameter.edit(&draft.text.text) {
        Ok(Some(value)) => {
            replace_literal(tab, parameter, &value);
            files::sync_title(state, tx);
        }
        Ok(None) => {}
        Err(error) => {
            draft.error = Some(error);
            tab.model_ui.parameters.drafts.insert(binding.into(), draft);
            return false;
        }
    }
    true
}

fn replace_literal(tab: &mut Tab, parameter: &model::Parameter, value: &str) {
    tab.document.edit.undo_group(|edit| {
        edit.set_selection(parameter.literal.start, parameter.literal.end);
        edit.insert_user(value);
    });
}

fn step(state: &mut State, id: TabId, binding: &str, increase: bool, tx: &mut Tx) {
    let Some(tab) = state.tabs.active_mut().filter(|tab| tab.id == id) else {
        return;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some(parameter) = model
        .exposed_parameters
        .iter()
        .find(|p| p.binding == binding)
    else {
        return;
    };
    if let Some(value) = parameter.stepped(increase) {
        tab.model_ui.parameters.drafts.remove(binding);
        replace_literal(tab, parameter, &value);
        files::sync_title(state, tx);
    }
}

pub fn pane(tab: &Tab, kit: &Kit, parameters: &[model::Parameter]) -> El {
    let id = tab.id;
    let close = close_button(
        kit,
        "model-parameters-close",
        "Close Parameters",
        move |state| {
            if let Some(tab) = state.tabs.get_mut(id) {
                toggle(tab);
            }
        },
    );
    let mut list = col().w_full().gap(8.);
    for (index, parameter) in parameters.iter().enumerate() {
        if index != 0 {
            list = list.child(col().w_full().h(1.).fill(tok::theme(true).card_border));
        }
        list = list.child(field(tab, kit, parameter));
    }
    drawer(kit, "model-parameters", "Parameters", 306., close, list)
}

fn field(tab: &Tab, kit: &Kit, param: &model::Parameter) -> El {
    let id = tab.id;
    let revision = tab.document.revision();
    let initial = TextEdit::new(&tab.document.edit.text[param.literal.clone()]);
    let draft = tab
        .model_ui
        .parameters
        .drafts
        .get(&param.binding)
        .filter(|draft| draft.revision == revision);
    let binding = param.binding.clone();
    let submit = binding.clone();
    let blur = binding.clone();
    let mut input = TextInput::new(draft.map_or(&initial, |draft| &draft.text))
        .label(&param.label)
        .on_edit_opt(move |state: &mut State| {
            let tab = state
                .tabs
                .active_mut()
                .filter(|tab| tab.id == id && tab.document.revision() == revision)?;
            let draft = tab
                .model_ui
                .parameters
                .drafts
                .entry(binding.clone())
                .or_insert_with(|| Draft {
                    revision,
                    text: initial.clone(),
                    error: None,
                });
            if draft.revision != revision {
                *draft = Draft {
                    revision,
                    text: initial.clone(),
                    error: None,
                };
            }
            Some(&mut draft.text)
        })
        .on_submit(move |s: &mut State, tx: &mut Tx| {
            if commit(s, id, &submit, tx) {
                tx.blur();
            }
        })
        .on_blur(move |s: &mut State, tx: &mut Tx| {
            commit(s, id, &blur, tx);
        });
    if param.step.is_some() {
        input = input
            .leading(step_button(id, param, false, kit))
            .trailing(step_button(id, param, true, kit));
    }
    let input = input
        .build(kit)
        .w_full()
        .key(format!("model-parameter-{}", param.binding));
    form_field(kit, &param.label, input, param.description.as_deref()).children(
        draft.and_then(|draft| draft.error.as_ref()).map(|error| {
            text(error)
                .font(type_::LABEL)
                .color(kit.c.danger.fg)
                .wrap()
                .key(format!("model-parameter-error-{}", param.binding))
        }),
    )
}

pub(super) fn form_field(kit: &Kit, label: &str, input: El, help: Option<&str>) -> El {
    let label = text(label)
        .font(type_::BODY)
        .color(tok::theme(true).text)
        .wrap()
        .w(0.)
        .min_w(0.)
        .grow(1.);
    col()
        .w_full()
        .gap(4.)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.)
                .child(label)
                .child(col().w(0.).min_w(0.).grow(1.).child(input)),
        )
        .children(help.filter(|help| !help.is_empty()).map(|help| {
            text(help)
                .font(rune::TextStyle::new(11., 400.))
                .color(kit.c.text_muted.mix(kit.c.layer_01, 0.12))
                .wrap()
                .w_full()
        }))
}

fn step_button(id: TabId, param: &model::Parameter, increase: bool, kit: &Kit) -> El {
    let binding = param.binding.clone();
    let key = if increase { "up" } else { "down" };
    step_control(
        kit,
        increase,
        &param.label,
        format!("model-parameter-{key}-{}", param.binding),
        param.stepped(increase).is_none(),
        true,
        move |state: &mut State, tx: &mut Tx| step(state, id, &binding, increase, tx),
    )
}

pub(super) fn stepped_input(
    input: TextInput,
    kit: &Kit,
    label: &str,
    key: &str,
    [down, up]: [Option<f64>; 2],
    set: impl Fn(&mut State, &mut Tx, f64) + Clone + 'static,
) -> TextInput {
    let button = |increase, next: Option<f64>| {
        let set = set.clone();
        let direction = if increase { "up" } else { "down" };
        step_control(
            kit,
            increase,
            label,
            format!("{key}-{direction}"),
            next.is_none(),
            false,
            move |state: &mut State, tx: &mut Tx| {
                if let Some(value) = next {
                    set(state, tx, value);
                }
            },
        )
    };
    input
        .leading(button(false, down))
        .trailing(button(true, up))
}

fn step_control<M>(
    kit: &Kit,
    increase: bool,
    label: &str,
    key: String,
    disabled: bool,
    focusable: bool,
    on_press: impl rune::IntoPressHandler<M>,
) -> El {
    let action = if increase { "Increase" } else { "Decrease" };
    let button = IconButton::from_el_with(move |ink| {
        let mut shape = Shape::new().stroke(vec![[3., 7.], [11., 7.]], 1.4, ink);
        if increase {
            shape = shape.stroke(vec![[7., 3.], [7., 11.]], 1.4, ink);
        }
        canvas(shape).size(14., 14.).inert()
    })
    .label(format!("{action} {label}"))
    .variant(rune_kit_core::IconButtonVariant::Ghost)
    .side(22.)
    .disabled(disabled)
    .on_press(on_press)
    .build(kit)
    .radius(0.)
    .focusable(focusable)
    .key(key);
    let divider = col()
        .w(1.)
        .h(14.)
        .fill(tok::theme(true).card_border)
        .inert();
    let slot = row().items_center().gap(2.);
    if increase {
        slot.child(divider).child(button)
    } else {
        slot.child(button).child(divider)
    }
}
