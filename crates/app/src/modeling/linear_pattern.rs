use super::*;

pub(super) struct Draft {
    seed: String,
    revision: crate::document::Revision,
    fields: [[TextEdit; 2]; 3],
}

impl Draft {
    fn options(&self) -> Option<String> {
        let mut options = String::new();
        let mut instances = 1u32;
        for (axis, [count, spacing]) in ["x", "y", "z"].into_iter().zip(&self.fields) {
            let count = count.text.trim().parse::<u32>().ok()?;
            if count == 0 {
                return None;
            }
            instances = instances.checked_mul(count)?;
            if count == 1 {
                continue;
            }
            let spacing: f64 = spacing.text.trim().parse().ok()?;
            if !spacing.is_finite() || spacing == 0. {
                return None;
            }
            use std::fmt::Write as _;
            write!(
                options,
                ", {axis}: {{ count: {count}, spacing: {spacing} }}"
            )
            .unwrap();
        }
        (2..=4096).contains(&instances).then_some(options)
    }
}

pub(super) fn start(tab: &mut Tab, seed: &str) {
    cancel_tools(tab);
    tab.model_ui.pattern = Some(Draft {
        seed: seed.into(),
        revision: tab.document.revision(),
        fields: std::array::from_fn(|_| [TextEdit::new("1"), TextEdit::new("10")]),
    });
}

fn apply(tab: &mut Tab) -> bool {
    let Some(draft) = tab
        .model_ui
        .pattern
        .as_ref()
        .filter(|d| d.revision == tab.document.revision())
    else {
        return false;
    };
    let Some(options) = draft.options() else {
        return false;
    };
    let source = &tab.document.edit.text;
    let Ok(model) = model::read(source) else {
        return false;
    };
    if !model
        .by_binding(&draft.seed)
        .is_some_and(|seed| model.is_current(seed) && !seed.body.hidden)
    {
        return false;
    }
    let [binding, _] = model.next_output_bindings(["pattern", "body"]);
    let (range, before, after) = model.declaration_site(source);
    let statement = format!(
        "{before}\nconst {binding} = pattern({}, {{ type: \"linear\"{options} }});\n{after}",
        draft.seed
    );
    let edit = &mut tab.document.edit;
    edit.set_selection(range.start, range.end);
    edit.insert_user(&statement);
    tab.model_ui.pattern = None;
    solid_selection::clear(tab);
    true
}

pub(super) fn controls(tab: &Tab, kit: &Kit, draft: &Draft) -> El {
    let id = tab.id;
    let mut group = col().gap(6.).key("model-linear-pattern-controls").child(
        text("Linear Pattern")
            .font(type_::BODY)
            .color(kit.c.text_base),
    );
    for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
        let mut fields = row()
            .key(axis)
            .gap(4.)
            .items_center()
            .child(text(axis).w(12.).font(type_::BODY).color(kit.c.text_base));
        for (j, label) in ["Count", "Spacing (mm)"].into_iter().enumerate() {
            fields = fields.child(
                col()
                    .key(label)
                    .gap(2.)
                    .child(
                        text(label)
                            .font(rune::TextStyle::new(11., 400.))
                            .color(kit.c.text_muted),
                    )
                    .child(
                        TextInput::new(&draft.fields[i][j])
                            .label(format!("{axis} {label}"))
                            .on_edit_opt(move |s: &mut State| {
                                Some(
                                    &mut s.tabs.get_mut(id)?.model_ui.pattern.as_mut()?.fields[i]
                                        [j],
                                )
                            })
                            .build(kit)
                            .w(if j == 0 { 53. } else { 77. })
                            .key(format!(
                                "model-pattern-{}-{i}",
                                if j == 0 { "count" } else { "spacing" }
                            )),
                    ),
            );
        }
        group = group.child(fields);
    }
    group
        .child(
            text("Count includes the original.")
                .font(rune::TextStyle::new(11., 400.))
                .color(kit.c.text_muted),
        )
        .child(
            action("Create Pattern", Glyph::Pattern)
                .disabled(draft.revision != tab.document.revision() || draft.options().is_none())
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if s.tabs.get_mut(id).is_some_and(apply) {
                        tx.focus("preview-surface", false);
                        files::sync_title(s, tx);
                    }
                })
                .build(kit, "model-pattern-apply"),
        )
        .child(
            action("Cancel", Glyph::Cancel)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Some(tab) = s.tabs.get_mut(id) {
                        tab.model_ui.pattern = None;
                        tx.focus("preview-surface", false);
                    }
                })
                .build(kit, "model-pattern-cancel"),
        )
}
