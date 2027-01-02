use std::collections::{BTreeMap, BTreeSet};

use rune::tok::{self, type_};
use rune::{El, ScrollSpec, Shape, canvas, col, row, text};
use rune_kit_core::{Button, IconButton, Kit, NumberField, NumberFieldState, Slider, Switch};
use scadence_openscad::{Control, Param, ParamValue, parameters};

use crate::{
    State,
    document::Revision,
    tabs::{Tab, TabId},
};

#[derive(Default)]
pub struct Customize {
    pub open: bool,
    pub revision: u64,
    source: Option<Revision>,
    fields: Vec<Field>,
    collapsed: BTreeSet<String>,
}

struct Field {
    spec: Param,
    number: Option<NumberFieldState>,
    override_value: Option<ParamValue>,
}

impl Field {
    fn new(spec: Param) -> Self {
        let number = match spec.value {
            ParamValue::Number(n) => Some(NumberFieldState::new(Some(n))),
            _ => None,
        };
        Self {
            spec,
            number,
            override_value: None,
        }
    }
}

impl Customize {
    pub fn sync(&mut self, source: &str, revision: Revision) -> bool {
        if (!self.open && self.source.is_none()) || self.source == Some(revision) {
            return false;
        }
        self.source = Some(revision);
        let Some(schema) = parameters(source) else {
            return false;
        };
        let mut old: BTreeMap<_, _> = self
            .fields
            .drain(..)
            .map(|field| (field.spec.name.clone(), field))
            .collect();
        let mut seen = BTreeSet::new();
        self.fields = schema
            .into_iter()
            .rev()
            .filter(|spec| {
                matches!(
                    spec.control,
                    Control::Number | Control::Slider { .. } | Control::Checkbox
                ) && seen.insert(spec.name.clone())
            })
            .map(|spec| match old.remove(&spec.name) {
                Some(field) if field.spec == spec => field,
                _ => Field::new(spec),
            })
            .collect();
        self.fields.reverse();
        true
    }

    pub fn overrides(&self) -> Vec<(String, ParamValue)> {
        self.fields
            .iter()
            .filter_map(|field| Some((field.spec.name.clone(), field.override_value.clone()?)))
            .collect()
    }

    fn field_mut(&mut self, name: &str) -> Option<&mut Field> {
        self.fields.iter_mut().find(|field| field.spec.name == name)
    }

    fn set(&mut self, name: &str, value: ParamValue) {
        let Some(field) = self.field_mut(name) else {
            return;
        };
        let replacement = (value != field.spec.value).then_some(value);
        if field.override_value != replacement {
            field.override_value = replacement;
            self.revision += 1;
        }
    }

    fn reset(&mut self) {
        for field in &mut self.fields {
            if let (Some(number), ParamValue::Number(default)) =
                (&mut field.number, &field.spec.value)
            {
                number.set_value(Some(*default));
            }
            field.override_value = None;
        }
        self.revision += 1;
    }
}

pub(crate) fn viewport_toolbar(kit: &Kit) -> El {
    col()
        .key("viewport-toolbar")
        .w(42.)
        .min_w(42.)
        .gap(4.)
        .padding(4.)
        .radius(9.)
        .fill(kit.c.layer_01)
        .border(1., tok::theme(true).card_border)
}

pub(crate) fn fit_button(label: &str) -> IconButton {
    IconButton::from_el_with(|ink| {
        let mut shape = Shape::new();
        for (x, y, dx, dy) in [
            (3.0, 3.0, 1.0, 1.0),
            (15.0, 3.0, -1.0, 1.0),
            (3.0, 15.0, 1.0, -1.0),
            (15.0, 15.0, -1.0, -1.0),
        ] {
            shape = shape.stroke(vec![[x, y + 4.0 * dy], [x, y], [x + 4.0 * dx, y]], 1.5, ink);
        }
        canvas(shape).size(18.0, 18.0).inert()
    })
    .label(label)
    .help(label)
    .side(34.0)
}

#[cfg(feature = "solidcraft")]
pub(crate) fn studio_switch(kit: &Kit, in_studio: bool) -> El {
    let label = if in_studio { "Modeling" } else { "Studio" };
    IconButton::from_el_with(move |ink| {
        let shape = if in_studio {
            Shape::new()
                .stroke(
                    vec![
                        [3., 5.],
                        [9., 2.],
                        [15., 5.],
                        [15., 12.],
                        [9., 16.],
                        [3., 12.],
                        [3., 5.],
                        [9., 9.],
                        [15., 5.],
                    ],
                    1.4,
                    ink,
                )
                .stroke(vec![[9., 9.], [9., 16.]], 1.4, ink)
        } else {
            Shape::new()
                .stroke(
                    vec![
                        [2., 5.],
                        [6., 5.],
                        [7., 3.],
                        [11., 3.],
                        [12., 5.],
                        [16., 5.],
                        [16., 14.],
                        [2., 14.],
                        [2., 5.],
                    ],
                    1.4,
                    ink,
                )
                .stroke(
                    vec![[9., 6.], [12., 9.], [9., 12.], [6., 9.], [9., 6.]],
                    1.4,
                    ink,
                )
        };
        canvas(shape).size(18., 18.).inert()
    })
    .label(label)
    .help(label)
    .side(34.)
    .on_press(move |s: &mut State, tx: &mut rune::Tx| {
        if in_studio {
            s.studio = None;
        } else {
            crate::studio::open(s, tx);
        }
    })
    .build(kit)
    .key(if in_studio {
        "studio-exit"
    } else {
        "studio-enter"
    })
}

pub fn overlay(tab: &Tab, kit: &Kit, cube: El) -> El {
    let id = tab.id;
    let open = tab.customize.open;
    let accent = kit.c.border_focus;
    let sliders = |ink| {
        let mut shape = Shape::new();
        for (y, x) in [(4.0, 6.0), (9.0, 12.0), (14.0, 8.0)] {
            shape = shape.stroke(vec![[2.0, y], [16.0, y]], 1.25, ink).stroke(
                vec![[x, y - 2.0], [x, y + 2.0]],
                2.0,
                ink,
            );
        }
        canvas(shape).size(18.0, 18.0).inert()
    };
    let button = IconButton::from_el_with(sliders)
        .label("Customize")
        .help("Show or hide model parameters")
        .expanded(open)
        .skin_with(move |mut skin| {
            if open {
                skin.fill = skin.fill.mix(accent, 0.30);
                skin.ring = Some((1.0, accent));
            }
            skin
        })
        .side(34.0)
        .on_press(move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                tab.camera.appearance_open = false;
                tab.customize.open = !tab.customize.open;
                tab.customize
                    .sync(&tab.document.edit.text, tab.document.revision());
            }
        })
        .build(kit)
        .key("customize-toggle");
    let fit = fit_button("Fit Model")
        .on_press(move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                crate::preview::fit(tab);
            }
        })
        .build(kit)
        .key("preview-fit");
    let model = tab.document.is_model();
    let history_error = tab.preview.has_history_error();
    let history = model.then(|| {
        IconButton::from_el_with(move |ink| {
            let path = (0..=24)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 24.0;
                    [9.0 + a.cos() * 6.5, 9.0 + a.sin() * 6.5]
                })
                .collect::<Vec<_>>();
            let shape = Shape::new().stroke(path, 1.4, ink).stroke(
                vec![[9.0, 5.0], [9.0, 9.0], [12.0, 10.0]],
                1.4,
                ink,
            );
            let shape = if history_error {
                let badge = (0..=16)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::TAU / 16.;
                        [15.2 + a.cos() * 3., 2.8 + a.sin() * 3.]
                    })
                    .collect::<Vec<_>>();
                shape.fill(badge, rune::Color::srgb(0xef4444))
            } else {
                shape
            };
            canvas(shape).size(18.0, 18.0).inert()
        })
        .label(if history_error {
            "History · Model error"
        } else {
            "History"
        })
        .expanded(tab.model_ui.history)
        .side(34.0)
        .on_press(move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                tab.camera.appearance_open = false;
                tab.model_ui.history = !tab.model_ui.history;
                if tab.model_ui.history && tab.model_ui.parameters.open {
                    crate::modeling::parameters::toggle(tab);
                }
            }
        })
        .build(kit)
        .key("model-history-toggle")
    });
    let inputs = model
        .then(|| scadence_openscad::model::read(&tab.document.edit.text).ok())
        .flatten()
        .map(|model| model.exposed_parameters)
        .filter(|inputs| !inputs.is_empty());
    let parameters = inputs.as_ref().map(|_| {
        IconButton::from_el_with(sliders)
            .label("Parameters")
            .expanded(tab.model_ui.parameters.open)
            .side(34.0)
            .on_press(move |state: &mut State| {
                if let Some(tab) = state.tabs.get_mut(id) {
                    tab.camera.appearance_open = false;
                    crate::modeling::parameters::toggle(tab);
                }
            })
            .build(kit)
            .key("model-parameters-toggle")
    });
    let appearance = IconButton::from_el_with(|ink| {
        let lens: Vec<_> = (0..=24)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 24.;
                [9. + a.cos() * 2.8, 9. + a.sin() * 2.8]
            })
            .collect();
        let shape = Shape::new()
            .stroke(
                vec![
                    [1., 9.],
                    [5., 5.],
                    [9., 3.5],
                    [13., 5.],
                    [17., 9.],
                    [13., 13.],
                    [9., 14.5],
                    [5., 13.],
                    [1., 9.],
                ],
                1.25,
                ink,
            )
            .stroke(lens, 1.25, ink);
        canvas(shape).size(18., 18.).inert()
    })
    .label("Appearance")
    .disabled(crate::modeling::workspace::editing(tab))
    .expanded(tab.camera.appearance_open)
    .side(34.)
    .on_press(move |state: &mut State, tx: &mut rune::Tx| {
        if let Some(tab) = state.tabs.get_mut(id) {
            tab.camera.appearance_open = !tab.camera.appearance_open;
            tx.instant();
        }
    })
    .build(kit)
    .key("appearance-toggle");
    let snap = model.then(|| {
        let on = !tab.model_ui.snap_disabled;
        let surface = kit.c.bg_button_neutral;
        IconButton::from_el_with(move |ink| {
            let bow = (0..=16).map(|i| {
                let t = i as f32 * std::f32::consts::PI / 16.;
                [9. - 5. * t.cos(), 10. + 5. * t.sin()]
            });
            let path: Vec<_> = [[4., 3.]]
                .into_iter()
                .chain(bow)
                .chain([[14., 3.]])
                .collect();
            let mut shape = Shape::new()
                .stroke(path, 2.2, ink)
                .stroke(vec![[3., 6.], [5., 6.]], 1., ink)
                .stroke(vec![[13., 6.], [15., 6.]], 1., ink);
            if !on {
                let slash = vec![[2., 16.], [16., 2.]];
                shape = shape
                    .stroke(slash.clone(), 4., surface)
                    .stroke(slash, 1.4, ink);
            }
            canvas(shape).size(18., 18.).inert()
        })
        .label("Snap")
        .help(if on {
            "Snap on · click to turn off"
        } else {
            "Snap off · click to turn on"
        })
        .side(34.)
        .on_press(move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                tab.model_ui.snap_disabled = !tab.model_ui.snap_disabled;
                crate::modeling::workspace::refresh_pointer(tab);
            }
        })
        .build(kit)
        .key("model-snap-toggle")
    });
    let toolbar = viewport_toolbar(kit)
        .children((!model).then_some(button))
        .child(fit)
        .children(history)
        .children(parameters)
        .child(appearance)
        .children(snap);
    #[cfg(feature = "solidcraft")]
    let toolbar =
        toolbar.children(crate::studio::available(tab).then(|| studio_switch(kit, false)));
    let mut dock = row()
        .key("preview-tools")
        .pin(Some(0.0), Some(8.0), Some(8.0), Some(8.0))
        .items_start()
        .gap(6.0)
        .child(
            col()
                .key("preview-cube-slot")
                .h_full()
                .min_w(0.0)
                .grow(1.0)
                .clip_rounded(0.0)
                .child(cube),
        )
        .child(kit.elevate(toolbar, &kit.elevation.floating));
    if model && tab.model_ui.history {
        dock = dock.child(crate::modeling::history(tab, kit));
    } else if let Some(inputs) = inputs.filter(|_| tab.model_ui.parameters.open) {
        dock = dock.child(crate::modeling::parameters::pane(tab, kit, &inputs));
    } else if open && !model {
        dock = dock.child(pane(tab, kit));
    }
    dock.children(
        tab.camera
            .appearance_open
            .then(|| appearance_panel(tab, kit).pin(None, Some(4.), Some(48.), None)),
    )
}

fn appearance_panel(tab: &Tab, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let id = tab.id;
    let angle = tab.camera.field_of_view;
    let label = if angle == 0. {
        "Orthographic".into()
    } else {
        format!("{angle:.0}° Perspective")
    };
    let panel = col()
        .key("appearance-panel")
        .w(244.)
        .padding(10.)
        .gap(8.)
        .radius(10.)
        .fill(kit.c.layer_01)
        .border(1., theme.card_border)
        .hit()
        .on_any_press(move |_: &mut State, _, p, tx| {
            if p.x < 0. || p.y < 0. || p.x > p.w || p.y > p.h {
                tx.elements_at(
                    p.window_x,
                    p.window_y,
                    move |state: &mut State, stack, tx| {
                        let on_toggle = stack.iter().any(|picked| {
                            picked
                                .path()
                                .split('/')
                                .any(|key| key == "appearance-toggle")
                        });
                        if !on_toggle && let Some(tab) = state.tabs.get_mut(id) {
                            tab.camera.appearance_open = false;
                            tx.instant();
                        }
                    },
                );
            }
        })
        .child(text("Projection").font(type_::TITLE).color(theme.text))
        .child(
            row()
                .w_full()
                .center()
                .child(
                    text("Orthographic")
                        .key("projection-orthographic-label")
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .pin(Some(0.), Some(0.), None, None),
                )
                .child(
                    text(format!("{angle:.0}°"))
                        .key("projection-value")
                        .font(type_::LABEL)
                        .color(kit.c.bg_accent),
                )
                .child(
                    text("Perspective")
                        .key("projection-perspective-label")
                        .font(type_::LABEL)
                        .color(theme.text_secondary)
                        .pin(None, Some(0.), Some(0.), None),
                ),
        )
        .child(
            Slider::new("projection-slider", angle)
                .range(0. ..=90.)
                .step(1.)
                .label("Projection")
                .hide_label()
                .fill()
                .value_text(label)
                .on_change(move |state: &mut State, value, _| {
                    if let Some(tab) = state.tabs.get_mut(id) {
                        tab.camera.field_of_view = value;
                    }
                })
                .build(kit),
        )
        .child(
            row()
                .w_full()
                .gap(4.)
                .child(
                    text("0°")
                        .grow(1.)
                        .font(type_::LABEL)
                        .color(theme.text_secondary),
                )
                .child(text("90°").font(type_::LABEL).color(theme.text_secondary)),
        );
    kit.elevate(panel, &kit.elevation.floating)
}

fn pane(tab: &Tab, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let id = tab.id;
    let mut list = col().w_full().gap(12.0);
    if tab.customize.fields.is_empty() {
        list = list.child(
            text("No numeric or boolean parameters")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    for group in tab
        .customize
        .fields
        .chunk_by(|a, b| a.spec.group == b.spec.group)
    {
        let name = group[0].spec.group.clone();
        let title = if name.is_empty() { "Parameters" } else { &name };
        let collapsed = tab.customize.collapsed.contains(&name);
        list = list.child(
            Button::new(format!("{} {title}", if collapsed { "▸" } else { "▾" }))
                .on_press(move |state: &mut State| {
                    if let Some(tab) = state.tabs.get_mut(id)
                        && !tab.customize.collapsed.remove(&name)
                    {
                        tab.customize.collapsed.insert(name.clone());
                    }
                })
                .build(kit),
        );
        if !collapsed {
            for field in group {
                list = list.child(control(id, field, kit));
            }
        }
    }
    let panel = col()
        .key("customize-panel")
        .w(264.0)
        .min_w(0.0)
        .shrink()
        .h_full()
        .gap(10.0)
        .padding(10.0)
        .fill(kit.c.layer_01)
        .radius(10.0)
        .border(1.0, theme.card_border)
        .hit()
        .child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(
                    text("Customize")
                        .grow(1.0)
                        .font(type_::TITLE)
                        .color(theme.text),
                )
                .child(
                    IconButton::from_el_with(|ink| {
                        let arc = (0..=24)
                            .map(|i| {
                                let angle = -2.35 + i as f32 * 0.225;
                                [9.0 + angle.cos() * 5.5, 9.0 + angle.sin() * 5.5]
                            })
                            .collect::<Vec<_>>();
                        let [x, y] = arc[0];
                        let shape = Shape::new().stroke(arc, 1.5, ink).stroke(
                            vec![[x, y - 3.5], [x, y], [x + 3.5, y]],
                            1.5,
                            ink,
                        );
                        canvas(shape).size(18.0, 18.0).inert()
                    })
                    .label("Reset parameters")
                    .on_press(move |state: &mut State| {
                        if let Some(tab) = state.tabs.get_mut(id) {
                            tab.customize.reset();
                        }
                    })
                    .build(kit)
                    .key("customize-reset"),
                ),
        )
        .child(
            col()
                .w_full()
                .h(0.0)
                .min_h(0.0)
                .grow(1.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    kit.elevate(panel, &kit.elevation.floating)
}

fn control(id: TabId, field: &Field, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let name = &field.spec.name;
    let label = name.replace('_', " ");
    let mut item = col().w_full().gap(4.0);
    if let Some(number) = &field.number {
        let edit_name = name.clone();
        let change_name = name.clone();
        let field_ui = NumberField::new(number)
            .label(label.clone())
            .allow_empty(false)
            .stepper(true)
            .on_edit_opt(move |state: &mut State| {
                state
                    .tabs
                    .get_mut(id)?
                    .customize
                    .field_mut(&edit_name)?
                    .number
                    .as_mut()
            })
            .on_change(move |state: &mut State, value| {
                if let Some(value) = value.filter(|v| v.is_finite())
                    && let Some(tab) = state.tabs.get_mut(id)
                {
                    tab.customize.set(&change_name, ParamValue::Number(value));
                }
            });
        let field_ui = match field.spec.control {
            Control::Slider { min, step, max } if min <= max => {
                field_ui.range(min..=max).step(step.unwrap_or(1.0))
            }
            _ => field_ui.step(
                if matches!(field.spec.value, ParamValue::Number(n) if n.fract() != 0.0) {
                    0.1
                } else {
                    1.0
                },
            ),
        };
        item = item
            .child(text(label).font(type_::BODY).color(theme.text))
            .child(
                field_ui
                    .build(kit)
                    .key(format!("parameter-{name}"))
                    .w_full(),
            );
    } else if let ParamValue::Bool(checked) =
        field.override_value.as_ref().unwrap_or(&field.spec.value)
    {
        let checked = *checked;
        let name = name.clone();
        item = item.child(
            Switch::new(checked)
                .label(label)
                .key(format!("parameter-{name}"))
                .on_toggle(move |state: &mut State| {
                    if let Some(tab) = state.tabs.get_mut(id) {
                        tab.customize.set(&name, ParamValue::Bool(!checked));
                    }
                })
                .build(kit),
        );
    }
    if let Some(description) = &field.spec.description {
        item = item.child(
            text(description.clone())
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    item
}
