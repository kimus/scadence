use rune_kit_core::{ColorPicker, Hsv, Slider};
use scadence_openscad::model::MaterialPreset;

use super::*;

pub(super) fn header(studio: &Session, kit: &Kit) -> El {
    let mut row = row().grow(1.0).gap(4.0);
    for (name, key, lighting) in [
        ("Materials", "studio-materials", false),
        ("Lighting", "studio-lighting", true),
    ] {
        row = row.child(
            Button::new(name)
                .disabled(studio.lighting_tab == lighting)
                .on_press(move |s: &mut State| {
                    if let Some(studio) = &mut s.studio {
                        studio.lighting_tab = lighting;
                    }
                })
                .build(kit)
                .key(key),
        );
    }
    row
}

pub(super) fn controls(studio: &Session, tab: &crate::tabs::Tab, kit: &Kit) -> El {
    if studio.lighting_tab {
        lighting(studio, kit)
    } else {
        materials(studio, tab, kit)
    }
}

fn settings_slider(
    kit: &Kit,
    locked: bool,
    key: &str,
    label: &str,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    change: impl Fn(&mut State, f32, bool, &mut Tx) + 'static,
) -> El {
    Slider::new(key, value)
        .range(range)
        .step(1.)
        .label(label)
        .disabled(locked)
        .on_change_tx(change)
        .build(kit)
}

fn picker(label: &str, rgb: [u8; 3], locked: bool) -> ColorPicker {
    ColorPicker::new(Hsv::from_srgb(rgb.map(|c| f32::from(c) / 255.)))
        .label(label)
        .size(176., 82.)
        .disabled(locked)
}

fn rgb(color: Hsv) -> StudioColor {
    StudioColor(color.to_srgb().map(|c| (c * 255.).round() as u8))
}

pub(super) fn swatch(StudioColor([r, g, b]): StudioColor) -> El {
    el().size(12., 12.)
        .radius(6.)
        .fill(rune::Color::srgb(u32::from_be_bytes([0, r, g, b])))
}

fn lighting(studio: &Session, kit: &Kit) -> El {
    let current = studio.shot.light_box;
    let locked = studio.locked();
    let mut presets = row().gap(4.);
    for (preset, name, key) in [
        (LightPreset::Dark, "Dark", "studio-dark"),
        (LightPreset::Neutral, "Neutral", "studio-neutral"),
        (LightPreset::Bright, "Bright", "studio-bright"),
    ] {
        let light_box = LightBox::from_preset(preset);
        presets = presets.child(
            Button::new(name)
                .disabled(locked || current == light_box)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    edit_shot(s, tx, |shot| shot.light_box = light_box);
                    persist_shot(s, tx);
                })
                .build(kit)
                .key(key),
        );
    }
    col()
        .w_full()
        .gap(8.)
        .child(presets)
        .child(settings_slider(
            kit,
            locked,
            "studio-light-box-brightness",
            "Brightness (%)",
            current.brightness * 100.,
            25. ..=250.,
            |s, value, done, tx| {
                edit_shot(s, tx, |shot| shot.light_box.brightness = value / 100.);
                if done {
                    persist_shot(s, tx);
                }
            },
        ))
        .child(settings_slider(
            kit,
            locked,
            "studio-light-direction",
            "Light direction (°)",
            current.rotation,
            -180. ..=180.,
            |s, value, done, tx| {
                edit_shot(s, tx, |shot| shot.light_box.rotation = value);
                if done {
                    persist_shot(s, tx);
                }
            },
        ))
        .child(
            picker("Light box color", current.color, locked)
                .on_change(|s: &mut State, color, tx| {
                    edit_shot(s, tx, |shot| shot.light_box.color = rgb(color).0)
                })
                .on_commit(|s: &mut State, _, tx| persist_shot(s, tx))
                .on_cancel(|s: &mut State, _, tx| restore_saved_shot(s, tx))
                .build(kit)
                .key("studio-light-box-color"),
        )
}

const PALETTE: [(MaterialPreset, &str, &str); 4] = [
    (
        MaterialPreset::PrintedPlastic,
        "Printed Plastic",
        "studio-preset-print",
    ),
    (MaterialPreset::Matte, "Matte", "studio-preset-matte"),
    (MaterialPreset::Glossy, "Glossy", "studio-preset-glossy"),
    (
        MaterialPreset::Translucent,
        "Translucent",
        "studio-preset-translucent",
    ),
];

pub(crate) fn appearance(material: StudioMaterial) -> (StudioColor, f32, f32) {
    let (color, roughness, transparency) = match material.preset {
        MaterialPreset::PrintedPlastic => ([141, 102, 90], 0.42, 0.),
        MaterialPreset::Matte => ([84, 89, 99], 0.78, 0.),
        MaterialPreset::Glossy => ([179, 125, 62], 0.16, 0.),
        MaterialPreset::Translucent => ([119, 190, 210], 0.24, 0.65),
    };
    (
        material.color.unwrap_or(StudioColor(color)),
        material.roughness.unwrap_or(roughness),
        material.transparency.unwrap_or(transparency),
    )
}

pub(super) fn material(studio: &Session, model: &model::Model, id: &str) -> StudioMaterial {
    studio
        .material_draft
        .as_ref()
        .and_then(|(body, value)| (body == id).then_some(*value))
        .or_else(|| model.studio_material(id))
        .unwrap_or_default()
}

fn materials(studio: &Session, tab: &crate::tabs::Tab, kit: &Kit) -> El {
    let Some(id) = &studio.selected_body else {
        return text("Select a solid in Items.").color(kit.c.text_muted);
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return el();
    };
    let Some(body) = model.feature(id) else {
        return text("Select a solid in Items.").color(kit.c.text_muted);
    };
    let current = material(studio, &model, id);
    let (color, roughness, transparency) = appearance(current);
    let name = PALETTE
        .iter()
        .find(|(preset, _, _)| *preset == current.preset)
        .unwrap()
        .1;
    let locked = studio.locked();
    let mut panel = col()
        .w_full()
        .gap(7.)
        .child(
            text(&body.body.name)
                .key(format!("studio-material-body-{id}"))
                .color(kit.c.text_base)
                .truncate_fade(),
        )
        .child(
            row()
                .gap(6.)
                .items_center()
                .child(swatch(color))
                .child(text(name).color(kit.c.text_base)),
        )
        .child(
            Button::new("Change…")
                .disabled(locked)
                .on_press(|s: &mut State| {
                    if let Some(studio) = &mut s.studio {
                        studio.material_palette = !studio.material_palette;
                    }
                })
                .build(kit)
                .key("studio-change-material"),
        );
    if studio.material_palette {
        for pair in PALETTE.chunks(2) {
            let mut cards = row().w_full().gap(5.);
            for &(preset, name, key) in pair {
                cards = cards.child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .padding(5.)
                        .gap(3.)
                        .radius(5.)
                        .fill(kit.c.layer_02)
                        .key(key)
                        .role("button")
                        .label(name)
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if let Some(studio) = &mut s.studio {
                                studio.material_palette = false;
                            }
                            update_material(s, tx, true, |value| {
                                *value = StudioMaterial {
                                    preset,
                                    ..Default::default()
                                }
                            });
                        })
                        .child(swatch(
                            appearance(StudioMaterial {
                                preset,
                                ..Default::default()
                            })
                            .0,
                        ))
                        .child(text(name).color(kit.c.text_base).wrap()),
                );
            }
            panel = panel.child(cards);
        }
    }
    panel
        .child(settings_slider(
            kit,
            locked,
            "studio-roughness",
            "Roughness (%)",
            roughness * 100.,
            5. ..=100.,
            |s, value, done, tx| {
                update_material(s, tx, done, |material| {
                    material.roughness = Some(value / 100.)
                });
            },
        ))
        .child(settings_slider(
            kit,
            locked,
            "studio-transparency",
            "Transparency (%)",
            transparency * 100.,
            0. ..=100.,
            |s, value, done, tx| {
                update_material(s, tx, done, |material| {
                    material.transparency = Some(value / 100.)
                });
            },
        ))
        .child(
            picker("Filament color", color.0, locked)
                .on_change(|s: &mut State, color, tx| {
                    update_material(s, tx, false, |material| material.color = Some(rgb(color)))
                })
                .on_commit(|s: &mut State, color, tx| {
                    update_material(s, tx, true, |material| material.color = Some(rgb(color)))
                })
                .on_cancel(|s: &mut State, _, tx| {
                    if let Some(studio) = &mut s.studio {
                        studio.material_draft = None;
                        studio.version += 1;
                        tx.wake_after(Duration::ZERO);
                    }
                })
                .build(kit)
                .key("studio-color"),
        )
        .child(
            Button::new("Reset to default")
                .disabled(locked || model.studio_material(id).is_none())
                .on_press(|s: &mut State, tx: &mut Tx| commit_material(s, tx, None))
                .build(kit)
                .key("studio-reset-material"),
        )
}

fn update_material(
    state: &mut State,
    tx: &mut Tx,
    done: bool,
    update: impl FnOnce(&mut StudioMaterial),
) {
    let (Some(studio), Some(tab)) = (&mut state.studio, state.tabs.active()) else {
        return;
    };
    let Some(id) = studio.selected_body.clone().filter(|_| !studio.locked()) else {
        return;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let mut current = material(studio, &model, &id);
    update(&mut current);
    if done {
        commit_material(state, tx, Some(current));
    } else {
        studio.material_draft = Some((id, current));
        studio.version += 1;
        tx.wake_after(Duration::ZERO);
    }
}

fn commit_material(state: &mut State, tx: &mut Tx, setting: Option<StudioMaterial>) {
    let Some(studio) = &mut state.studio else {
        return;
    };
    let Some(id) = studio.selected_body.clone().filter(|_| !studio.locked()) else {
        return;
    };
    studio.material_draft = None;
    studio.version += 1;
    tx.wake_after(Duration::ZERO);
    edit_document(state, tx, |model, source| {
        model.studio_material_edit(source, &id, setting)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_material_edit_and_light_rotation_are_independent() {
        let mut state = State::default();
        state.tabs.new_untitled();
        let tab = state.tabs.active_mut().unwrap();
        let edit = &mut tab.document.edit;
        edit.set_selection(0, edit.text.len());
        edit.insert_user(include_str!(
            "../../tests/fixtures/solidcraft/studio.scadence"
        ));
        let mut studio = Session::new(tab.render_revision(), None, None);
        studio.selected_body = Some("print".into());
        state.studio = Some(studio);
        let mut tx = Tx::default();
        update_material(&mut state, &mut tx, true, |value| {
            value.preset = MaterialPreset::Matte;
            value.color = Some(StudioColor([100, 40, 20]));
        });
        let before = state.studio.as_ref().unwrap().shot;
        edit_shot(&mut state, &mut tx, |shot| shot.light_box.rotation = 70.);
        persist_shot(&mut state, &mut tx);
        let model = model::read(&state.tabs.active().unwrap().document.edit.text).unwrap();
        let settings = model.studio_settings().unwrap();
        assert_eq!(
            settings.camera,
            StudioCamera {
                yaw: before.yaw,
                pitch: before.pitch,
                zoom: before.zoom,
                pan: before.pan,
            }
        );
        assert_eq!(settings.lighting.rotation, 70.);
        assert_eq!(
            model.studio_material("print").unwrap().color,
            Some(StudioColor([100, 40, 20]))
        );
        assert!(model.studio_material("backdrop").is_none());
        commit_material(&mut state, &mut tx, None);
        let reset = model::read(&state.tabs.active().unwrap().document.edit.text).unwrap();
        assert!(reset.studio_material("print").is_none());
        assert_eq!(reset.studio_settings().unwrap().lighting.rotation, 70.);
    }
}
