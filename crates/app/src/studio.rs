use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering, mpsc::TryRecvError},
    time::Duration,
};

use rune::{El, Image, ImageCache, Tx, col, el, row, text};
use rune_kit_core::{Button, Dialog, Kit, Select, SelectState};

mod inspector;
pub(crate) use inspector::appearance;
use scadence_openscad::model::{
    self, LightPreset, StudioCamera, StudioColor, StudioMaterial, StudioResolution, StudioSettings,
};

use crate::{
    State,
    studio_backend::{Frame, Job, RenderControl, Visibility, Worker},
    tabs::RenderRevision,
};

const WAIT: Duration = Duration::from_millis(32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    /// Target offset in units of the visible solids' bounding radius.
    pub pan: [f32; 3],
    pub light_box: LightBox,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            yaw: -0.65,
            pitch: 0.34,
            zoom: 1.0,
            pan: [0.; 3],
            light_box: LightBox::preset(true),
        }
    }
}

impl Shot {
    fn load(&mut self, settings: Option<&StudioSettings>) {
        let defaults = StudioSettings::default();
        let settings = settings.unwrap_or(&defaults);
        self.yaw = settings.camera.yaw;
        self.pitch = settings.camera.pitch;
        self.zoom = settings.camera.zoom;
        self.pan = settings.camera.pan;
        self.light_box = LightBox::from_preset(settings.lighting.preset);
        self.light_box.rotation = settings.lighting.rotation;
        if let Some(color) = settings.lighting.color {
            self.light_box.color = color.0;
        }
        if let Some(brightness) = settings.lighting.brightness {
            self.light_box.brightness = brightness;
        }
    }

    fn write_to(self, settings: &mut StudioSettings) {
        settings.camera = StudioCamera {
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            pan: self.pan,
        };
        let defaults = LightBox::from_preset(self.light_box.preset);
        settings.lighting.preset = self.light_box.preset;
        settings.lighting.rotation = self.light_box.rotation;
        settings.lighting.color =
            (self.light_box.color != defaults.color).then_some(StudioColor(self.light_box.color));
        settings.lighting.brightness =
            (self.light_box.brightness != defaults.brightness).then_some(self.light_box.brightness);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LightBox {
    pub preset: LightPreset,
    pub color: [u8; 3],
    pub brightness: f32,
    pub rotation: f32,
}

impl LightBox {
    pub fn preset(dark: bool) -> Self {
        Self::from_preset(if dark {
            LightPreset::Dark
        } else {
            LightPreset::Neutral
        })
    }

    fn from_preset(preset: LightPreset) -> Self {
        let (color, brightness) = match preset {
            LightPreset::Dark => ([39, 42, 47], 1.6),
            LightPreset::Neutral => ([184, 188, 192], 1.0),
            LightPreset::Bright => ([220, 223, 229], 1.3),
        };
        Self {
            preset,
            color,
            brightness,
            rotation: 0.,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    #[cfg(test)]
    Preview,
    Final(StudioResolution),
}

const RESOLUTIONS: [(StudioResolution, &str, u32, u32); 4] = [
    (StudioResolution::Hd, "720p", 1280, 720),
    (StudioResolution::FullHd, "1080p", 1920, 1080),
    (StudioResolution::Qhd, "1440p", 2560, 1440),
    (StudioResolution::Uhd, "4K", 3840, 2160),
];

fn resolution_settings(resolution: StudioResolution) -> (&'static str, u32, u32) {
    let &(_, label, width, height) = RESOLUTIONS
        .iter()
        .find(|row| row.0 == resolution)
        .expect("preset dimensions");
    (label, width, height)
}

impl Quality {
    pub fn size(self) -> (u32, u32, u32) {
        match self {
            #[cfg(test)]
            Self::Preview => (480, 270, 24),
            Self::Final(resolution) => {
                let (_, width, height) = resolution_settings(resolution);
                (width, height, 64)
            }
        }
    }
}

struct Picture {
    size: [u32; 2],
    image: Image,
    png: Arc<[u8]>,
}

pub struct Session {
    revision: RenderRevision,
    geometry: String,
    visibility: Visibility,
    shot: Shot,
    lighting_tab: bool,
    material_palette: bool,
    material_draft: Option<(String, StudioMaterial)>,
    selected_body: Option<String>,
    viewport_moved: bool,
    inspector_closed: bool,
    worker: Option<Worker>,
    images: ImageCache,
    final_image: Option<Picture>,
    overwrite: Option<PathBuf>,
    message: Option<String>,
    version: u64,
    running: Option<Job>,
    control: Option<Arc<RenderControl>>,
    progress: u32,
    resolution: StudioResolution,
    final_request: Option<(Shot, StudioResolution)>,
    serial: u64,
}

pub fn available(tab: &crate::tabs::Tab) -> bool {
    tab.document.is_model() && crate::solidcraft::preferred()
}

pub fn open(state: &mut State, tx: &mut Tx) {
    let Some(tab) = state.tabs.active().filter(|tab| available(tab)) else {
        return;
    };
    if state.studio.is_some() {
        return;
    }
    let mut session = Session::new(tab.render_revision(), None, None);
    if let Some(wake) = &state.studio_waker {
        session.images = ImageCache::new(Arc::clone(wake));
    }
    session.refresh(tab);
    state.studio = Some(session);
    state.studio_resolution_select = SelectState::default();
    tx.wake_after(Duration::ZERO);
}

impl Session {
    pub(crate) fn shot(&self) -> Shot {
        self.shot
    }

    pub(crate) fn selected(&self, id: &str) -> bool {
        self.selected_body.as_deref() == Some(id)
    }

    fn select_body(&mut self, id: Option<&str>) {
        if self.selected_body.as_deref() != id {
            self.selected_body = id.map(str::to_owned);
            self.material_palette = false;
            self.material_draft = None;
        }
        if id.is_some() {
            self.lighting_tab = false;
        }
    }

    pub(crate) fn viewport_color(&self, id: &str) -> Option<[u8; 3]> {
        if !self.visibility.visible.contains(id) {
            return None;
        }
        let material = self
            .material_draft
            .as_ref()
            .filter(|(body, _)| body == id)
            .map(|(_, material)| *material)
            .or_else(|| self.visibility.materials.get(id).copied())
            .unwrap_or_default();
        Some(appearance(material).0.0)
    }

    fn new(revision: RenderRevision, worker: Option<Worker>, message: Option<String>) -> Self {
        Self {
            revision,
            geometry: String::new(),
            visibility: Visibility::default(),
            shot: Shot::default(),
            lighting_tab: false,
            material_palette: false,
            material_draft: None,
            selected_body: None,
            viewport_moved: false,
            inspector_closed: false,
            worker,
            images: ImageCache::new(Arc::new(|| {})),
            final_image: None,
            overwrite: None,
            message,
            version: 1,
            running: None,
            control: None,
            progress: 0,
            resolution: StudioResolution::default(),
            final_request: None,
            serial: 0,
        }
    }

    fn refresh(&mut self, tab: &crate::tabs::Tab) {
        self.revision = tab.render_revision();
        let source = &tab.document.edit.text;
        let model = match model::read(source) {
            Ok(model) => model,
            Err(error) => {
                self.invalidate();
                self.message = Some(error);
                self.worker = None;
                self.running = None;
                self.control = None;
                return;
            }
        };
        let before = self.shot;
        let previous_resolution = self.resolution;
        self.shot.load(model.studio_settings());
        self.resolution = model
            .studio_settings()
            .map_or_else(StudioResolution::default, |settings| settings.resolution);
        let visibility = Visibility::from_model(&model);
        let geometry = model.geometry_source(source);
        let reuse = self.worker.is_some() && self.geometry == geometry;
        if !reuse || self.shot != before || self.visibility != visibility {
            self.invalidate();
        } else if self.resolution != previous_resolution {
            if self.locked() {
                self.final_request = None;
                self.stop_job();
            }
            self.final_image = None;
            self.overwrite = None;
        }
        self.visibility = visibility;
        if reuse {
            return;
        }
        self.geometry = geometry.into_owned();
        self.running = None;
        self.control = None;
        self.worker = match Worker::spawn(source.clone()) {
            Ok(worker) => Some(worker),
            Err(error) => {
                self.message = Some(error);
                None
            }
        };
    }

    fn stop_job(&self) {
        if let Some(control) = &self.control {
            control.cancelled.store(true, Ordering::Relaxed);
        }
    }

    fn invalidate(&mut self) {
        self.version += 1;
        self.material_draft = None;
        self.final_request = None;
        self.final_image = None;
        self.overwrite = None;
        self.message = None;
        self.stop_job();
    }

    fn locked(&self) -> bool {
        self.final_request.is_some() || self.running.is_some()
    }

    fn receive(&mut self, job: Job, result: Result<Frame, String>) -> bool {
        self.running = None;
        let canceled = self
            .control
            .take()
            .is_some_and(|control| control.cancelled.load(Ordering::Relaxed));
        canceled || self.complete(job, result)
    }

    fn complete(&mut self, job: Job, result: Result<Frame, String>) -> bool {
        if self.version != job.version {
            return false;
        }
        match result {
            Ok(frame) => {
                let picture = Picture {
                    size: [frame.width, frame.height],
                    image: self.images.rgba(frame.width, frame.height, frame.rgba),
                    png: frame.png,
                };
                self.final_image = Some(picture);
                self.message = None;
            }
            Err(error) => {
                self.message = Some(format!("Studio: {error}"));
            }
        }
        true
    }
}

pub fn poll(state: &mut State, tx: &mut Tx) -> bool {
    let Some(studio) = &mut state.studio else {
        return false;
    };
    let Some(tab) = state
        .tabs
        .active()
        .filter(|tab| tab.id == studio.revision.0)
    else {
        state.studio = None;
        return true;
    };
    let refreshed = tab.render_revision() != studio.revision;
    if refreshed {
        studio.refresh(tab);
    }
    let Some(worker) = &studio.worker else {
        return refreshed;
    };
    let completion = studio.running.map(|_| worker.receive.try_recv());
    let mut changed = refreshed
        | match completion {
            Some(Ok((job, result))) => studio.receive(job, result),
            Some(Err(TryRecvError::Disconnected)) => {
                studio.worker = None;
                studio.running = None;
                studio.control = None;
                studio.final_request = None;
                studio.message = Some("Studio worker stopped before delivering an image.".into());
                return true;
            }
            _ => false,
        };
    if studio.running.is_some() {
        if let Some(control) = &studio.control {
            let progress = control.percent.load(Ordering::Relaxed);
            changed |= progress != studio.progress;
            studio.progress = progress;
        }
        tx.wake_after(WAIT);
    } else if let Some((shot, resolution)) = studio.final_request.take() {
        studio.serial += 1;
        let job = Job {
            serial: studio.serial,
            version: studio.version,
            shot,
            quality: Quality::Final(resolution),
        };
        let mut view = studio.visibility.clone();
        if let Some((id, material)) = &studio.material_draft {
            view.materials.insert(id.clone(), *material);
        }
        let control = Arc::new(RenderControl::default());
        if studio
            .worker
            .as_ref()
            .is_some_and(|worker| worker.send.send((job, view, Arc::clone(&control))).is_ok())
        {
            studio.progress = 0;
            studio.control = Some(control);
            studio.running = Some(job);
            tx.wake_after(WAIT);
        } else {
            studio.worker = None;
            studio.message = Some("Studio worker could not accept the render request.".into());
        }
        changed = true;
    }
    changed
}

pub fn layers(state: &State, kit: &Kit) -> Vec<El> {
    let Some(studio) = &state.studio else {
        return Vec::new();
    };
    let mut layer = Vec::new();
    if let Some(final_image) = &studio.final_image {
        let mut footer = row()
            .w_full()
            .gap(8.0)
            .child(
                Button::new("Copy Image")
                    .on_press(copy)
                    .build(kit)
                    .key("studio-copy"),
            )
            .child(
                Button::new("Save PNG…")
                    .on_press(save)
                    .build(kit)
                    .key("studio-save"),
            );
        if let Some(message) = &studio.message {
            footer = footer.child(
                text(message)
                    .min_w(0.)
                    .shrink()
                    .truncate_fade()
                    .color(kit.c.text_muted),
            );
        }
        let [width, height] = final_image.size;
        Dialog::new(
            "studio-result",
            format!("Studio Render · {width} × {height}"),
        )
        .open(true)
        .width(780.)
        .fit()
        .body_padded(true)
        .on_close(|s: &mut State| {
            if let Some(studio) = &mut s.studio {
                studio.final_image = None;
                studio.overwrite = None;
                studio.message = None;
            }
        })
        .child(image_box(Some(final_image), 400., kit).key("studio-final-image"))
        .footer(footer)
        .build(kit, &mut layer);
        if let Some(path) = &studio.overwrite {
            let path = path.clone();
            Dialog::alert("studio-overwrite", "Replace existing PNG?")
                .open(true)
                .fit()
                .description(path.display().to_string())
                .on_close(|s: &mut State| {
                    if let Some(studio) = &mut s.studio {
                        studio.overwrite = None;
                    }
                })
                .footer(
                    row()
                        .gap(8.)
                        .child(
                            Button::new("Cancel")
                                .on_press(|s: &mut State| {
                                    if let Some(studio) = &mut s.studio {
                                        studio.overwrite = None;
                                    }
                                })
                                .build(kit)
                                .key("studio-cancel-replace"),
                        )
                        .child(
                            Button::new("Replace")
                                .on_press(move |s: &mut State| write(s, &path, true))
                                .build(kit)
                                .key("studio-replace"),
                        ),
                )
                .build(kit, &mut layer);
        }
    }
    layer
}

pub(crate) fn workspace(state: &State, tab: &crate::tabs::Tab, kit: &Kit) -> El {
    let Some(studio) = &state.studio else {
        return el();
    };
    let locked = studio.locked();
    let background = crate::studio_backend::background(studio.shot.light_box);
    let viewport = el()
        .grow(1.)
        .min_w(0.)
        .h_full()
        .hit()
        .fill(rune::Color::srgb(u32::from_be_bytes([
            0,
            background[0],
            background[1],
            background[2],
        ])))
        .effect(crate::preview::SLOT)
        .key("studio-preview")
        .label("Click to select, drag to orbit, right- or middle-drag to pan, scroll to zoom")
        .pointer_buttons([rune::PointerButton::Secondary, rune::PointerButton::Middle])
        .on_wheel(|s: &mut State, event, tx| {
            if event.dy == 0. || !event.dy.is_finite() {
                return false;
            }
            edit_shot(s, tx, |shot| {
                let range = StudioCamera::ZOOM_RANGE;
                shot.zoom =
                    (shot.zoom * (event.dy * 0.005).exp()).clamp(*range.start(), *range.end());
            });
            persist_shot(s, tx);
            true
        })
        .on_press(|s: &mut State, tx: &mut Tx| {
            if tx.button() != rune::PointerButton::Primary {
                return;
            }
            if let (Some(studio), Some(tab), Some(p)) =
                (&mut s.studio, s.tabs.active(), tx.press_point())
                && !std::mem::take(&mut studio.viewport_moved)
                && !studio.locked()
            {
                let picked = crate::preview::studio_pick(tab, studio, [p.x, p.y], [p.w, p.h]);
                studio.select_body(picked);
            }
        })
        .on_drag(|s: &mut State, drag, tx| {
            let Some(studio) = &mut s.studio else { return };
            if drag.phase == rune::Phase::Down {
                studio.viewport_moved = false;
                drag.data_xy = [0.; 2];
                return;
            }
            if drag.cancelled {
                restore_saved_shot(s, tx);
                return;
            }
            studio.viewport_moved |= drag.dx.hypot(drag.dy) > 3.;
            if !studio.viewport_moved {
                return;
            }
            let [x, y] = drag.data_xy;
            drag.data_xy = [drag.dx, drag.dy];
            let delta = [drag.dx - x, drag.dy - y];
            let pan = tx.button() != rune::PointerButton::Primary;
            edit_shot(s, tx, |shot| {
                if pan {
                    crate::preview::studio_pan(shot, [drag.w, drag.h], delta);
                } else {
                    shot.yaw = (shot.yaw + delta[0] * 0.012).rem_euclid(std::f32::consts::TAU);
                    shot.pitch = (shot.pitch + delta[1] * 0.012).clamp(0.06, 1.45);
                }
            });
            if drag.phase == rune::Phase::Up {
                persist_shot(s, tx);
            }
        });
    let controls = inspector::controls(studio, tab, kit);
    let status = studio.message.clone().unwrap_or_else(|| {
        if locked {
            if studio.progress > 0 && studio.final_request.is_none() {
                format!("Rendering… {}%", studio.progress)
            } else {
                "Preparing final render…".into()
            }
        } else {
            "Drag to orbit · Right- or middle-drag to pan · Scroll to zoom.".into()
        }
    });
    let mut overlays = Vec::new();
    let choices = RESOLUTIONS.map(|(_, label, _, _)| label);
    let resolution = Select::new("studio-resolution", &choices)
        .label("Resolution")
        .current(Some(resolution_settings(studio.resolution).0))
        .open_state(&state.studio_resolution_select, |s: &mut State| {
            &mut s.studio_resolution_select
        })
        .disabled(locked)
        .on_choose(|s: &mut State, label, tx| {
            if let Some((resolution, _, _, _)) = RESOLUTIONS.iter().find(|row| row.1 == label) {
                edit_settings(s, tx, |settings| settings.resolution = *resolution);
            }
        })
        .build(kit, &mut overlays);
    let mut scene = row().w_full().h(0.).grow(1.0).min_h(0.).gap(8.);
    if !state.items_closed {
        scene = scene.child(crate::files::navigator(state, kit, 213., || {
            items(studio, tab, kit)
        }));
    }
    let toolbar = crate::customize::viewport_toolbar(kit)
        .child(
            crate::customize::fit_button("Fit Shot")
                .disabled(locked)
                .on_press(fit_shot)
                .build(kit)
                .key("studio-fit"),
        )
        .child(crate::customize::studio_switch(kit, true));
    scene = scene.child(
        col().grow(1.).min_w(0.).h_full().child(viewport).child(
            kit.elevate(toolbar, &kit.elevation.floating)
                .pin(None, Some(8.), Some(8.), None),
        ),
    );
    if !studio.inspector_closed {
        scene = scene.child(crate::modeling::drawer_with_header(
            kit,
            "studio-inspector",
            inspector::header(studio, kit),
            224.,
            crate::modeling::close_button(
                kit,
                "studio-close-inspector",
                "Close Studio settings",
                |s| {
                    if let Some(studio) = &mut s.studio {
                        studio.inspector_closed = true;
                    }
                },
            ),
            controls,
        ));
    }
    col()
        .key("studio-workspace")
        .w_full()
        .h_full()
        .min_h(0.)
        .gap(8.)
        .child(
            row()
                .w_full()
                .gap(6.)
                .items_center()
                .child(
                    Button::new("Items panel")
                        .on_press(|s: &mut State| s.items_closed = !s.items_closed)
                        .build(kit)
                        .key("model-items-toggle"),
                )
                .child(el().grow(1.0))
                .child(
                    Button::new("Studio settings")
                        .on_press(|s: &mut State| {
                            if let Some(studio) = &mut s.studio {
                                studio.inspector_closed = !studio.inspector_closed;
                            }
                        })
                        .build(kit)
                        .key("studio-toggle-inspector"),
                ),
        )
        .child(scene)
        .child(
            row()
                .w_full()
                .gap(12.)
                .items_center()
                .child(
                    text(status)
                        .color(kit.c.text_muted)
                        .wrap()
                        .grow(1.0)
                        .key("studio-status"),
                )
                .child(text("Resolution").color(kit.c.text_muted))
                .child(resolution)
                .child(if locked {
                    Button::new("Cancel")
                        .on_press(cancel_render)
                        .build(kit)
                        .key("studio-cancel-render")
                } else {
                    Button::new("Render")
                        .disabled(studio.worker.is_none())
                        .on_press(request_render)
                        .build(kit)
                        .key("studio-render")
                }),
        )
        .children(overlays)
}

fn request_render(state: &mut State, tx: &mut Tx) {
    if let Some(studio) = &mut state.studio
        && !studio.locked()
    {
        studio.stop_job();
        studio.final_image = None;
        studio.message = None;
        studio.final_request = Some((studio.shot, studio.resolution));
        tx.wake_after(Duration::ZERO);
    }
}

fn cancel_render(state: &mut State, tx: &mut Tx) {
    if let Some(studio) = &mut state.studio {
        studio.final_request = None;
        studio.stop_job();
        studio.message = Some("Render canceled.".into());
        tx.wake_after(Duration::ZERO);
    }
}

fn items(studio: &Session, tab: &crate::tabs::Tab, kit: &Kit) -> El {
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return text("No finished solids");
    };
    let mut list = col().w_full().gap(4.).key("studio-items");
    for feature in model
        .bodies()
        .filter(|feature| !matches!(feature.geometry, model::Geometry::Imported(_)))
    {
        let body = &feature.body;
        let hidden = !studio.visibility.visible.contains(&body.id);
        let color = inspector::appearance(inspector::material(studio, &model, &body.id)).0;
        let id = body.id.clone();
        let select = id.clone();
        let key = format!("studio-eye-{id}");
        let mut item = row()
            .w_full()
            .gap(4.)
            .items_center()
            .key(format!("studio-item-{id}"));
        if studio.selected_body.as_ref() == Some(&id) {
            item = item.fill(kit.c.layer_02).radius(4.);
        }
        list = list.child(
            item.child(
                row()
                    .grow(1.0)
                    .min_w(0.)
                    .h(26.)
                    .gap(6.)
                    .items_center()
                    .role("button")
                    .key(format!("studio-select-{id}"))
                    .label(&body.name)
                    .on_press(move |s: &mut State| {
                        if let Some(studio) = &mut s.studio {
                            studio.select_body(Some(&select));
                        }
                    })
                    .child(inspector::swatch(color))
                    .child(
                        text(&body.name)
                            .min_w(0.)
                            .truncate_fade()
                            .color(kit.c.text_base),
                    ),
            )
            .child(
                crate::modeling::eye_button(kit, &body.name, hidden, move |s, tx| {
                    edit_settings(s, tx, |settings| {
                        if hidden {
                            settings.hidden_items.remove(&id);
                            settings.shown_items.insert(id.clone());
                        } else {
                            settings.shown_items.remove(&id);
                            settings.hidden_items.insert(id.clone());
                        }
                    });
                })
                .key(key),
            ),
        );
    }
    list
}

fn image_box(picture: Option<&Picture>, height: f32, kit: &Kit) -> El {
    let mut view = el().grow(1.0).min_w(0.).h(height).fill(kit.c.layer_01);
    if let Some(picture) = picture {
        view = view.pixels_fit(picture.image.pixels(), rune::SurfaceFit::Fit);
    }
    view
}

fn fit_shot(state: &mut State, tx: &mut Tx) {
    edit_shot(state, tx, |shot| {
        shot.pan = [0.; 3];
        shot.zoom = 1.;
    });
    persist_shot(state, tx);
}

fn edit_shot(state: &mut State, tx: &mut Tx, change: impl FnOnce(&mut Shot)) {
    if let Some(studio) = &mut state.studio
        && !studio.locked()
    {
        let previous = studio.shot;
        change(&mut studio.shot);
        if studio.shot != previous {
            studio.invalidate();
            tx.wake_after(Duration::ZERO);
        }
    }
}

fn restore_saved_shot(state: &mut State, tx: &mut Tx) {
    let Some(tab) = state.tabs.active() else {
        return;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    edit_shot(state, tx, |shot| shot.load(model.studio_settings()));
}

fn persist_shot(state: &mut State, tx: &mut Tx) {
    if let Some(shot) = state.studio.as_ref().map(|studio| studio.shot) {
        edit_settings(state, tx, |settings| shot.write_to(settings));
    }
}

fn edit_settings(state: &mut State, tx: &mut Tx, update: impl FnOnce(&mut StudioSettings)) {
    edit_document(state, tx, |model, source| {
        let mut settings = model.studio_settings().cloned().unwrap_or_default();
        let old = settings.clone();
        update(&mut settings);
        if old == settings {
            return Ok((source.len()..source.len(), String::new()));
        }
        model.studio_edit(source, &settings)
    });
}

fn edit_document(
    state: &mut State,
    tx: &mut Tx,
    change: impl FnOnce(&model::Model, &str) -> Result<(std::ops::Range<usize>, String), String>,
) {
    let Some(studio) = &mut state.studio else {
        return;
    };
    let Some(tab) = state
        .tabs
        .active_mut()
        .filter(|tab| tab.render_revision() == studio.revision)
    else {
        return;
    };
    if studio.locked() {
        return;
    }
    let result = apply_source(tab, change);
    match result {
        Ok(true) => {
            studio.refresh(tab);
            crate::files::sync_title(state, tx);
        }
        Ok(false) => (),
        Err(error) => studio.message = Some(error),
    }
}

fn apply_source(
    tab: &mut crate::tabs::Tab,
    change: impl FnOnce(&model::Model, &str) -> Result<(std::ops::Range<usize>, String), String>,
) -> Result<bool, String> {
    let edit = &mut tab.document.edit;
    let model = model::read(&edit.text)?;
    let (range, value) = change(&model, &edit.text)?;
    if edit.text[range.clone()] == value {
        return Ok(false);
    }
    edit.undo_group(|edit| {
        edit.set_selection(range.start, range.end);
        edit.insert_user(&value);
    });
    Ok(true)
}

pub fn undo(state: &mut State, redo: bool, tx: &mut Tx) -> bool {
    let (Some(studio), Some(tab)) = (&mut state.studio, state.tabs.active_mut()) else {
        return false;
    };
    if studio.locked() || studio.final_image.is_some() {
        return false;
    }
    let before = model::read(&tab.document.edit.text)
        .ok()
        .map(|model| model.geometry_source(&tab.document.edit.text).into_owned());
    if redo {
        tab.document.edit.redo();
    } else {
        tab.document.edit.undo();
    }
    // A changed model cannot be rendered against the old native scene.
    match model::read(&tab.document.edit.text) {
        Ok(model)
            if before.as_deref()
                == Some(model.geometry_source(&tab.document.edit.text).as_ref()) =>
        {
            studio.refresh(tab);
        }
        _ => state.studio = None,
    }
    crate::files::sync_title(state, tx);
    tx.wake_after(Duration::ZERO);
    true
}

fn copy(state: &mut State, tx: &mut Tx) {
    let Some(picture) = state
        .studio
        .as_ref()
        .and_then(|studio| studio.final_image.as_ref())
    else {
        return;
    };
    let id = picture.image.id();
    tx.copy_image_then(&picture.image, move |s: &mut State, result, _| {
        if let Some(studio) = &mut s.studio
            && studio
                .final_image
                .as_ref()
                .is_some_and(|p| p.image.id() == id)
        {
            studio.message = Some(match result {
                Ok(()) => "Image copied.".into(),
                Err(error) => format!("Copy failed: {error}"),
            });
        }
    });
}

fn save(state: &mut State, tx: &mut Tx) {
    let Some(picture) = state
        .studio
        .as_ref()
        .and_then(|studio| studio.final_image.as_ref())
    else {
        return;
    };
    let id = picture.image.id();
    tx.save_file(
        rune::FileDialogOptions {
            title: "Save Studio PNG".into(),
            file_name: Some("studio.png".into()),
            filters: vec![("PNG Image".into(), vec!["png".into()])],
            ..Default::default()
        },
        move |s: &mut State, result, _| {
            let Some(studio) = &mut s.studio else {
                return;
            };
            if !studio
                .final_image
                .as_ref()
                .is_some_and(|p| p.image.id() == id)
            {
                return;
            }
            match result {
                Ok(Some(mut path)) => {
                    if path
                        .extension()
                        .is_none_or(|ext| !ext.eq_ignore_ascii_case("png"))
                    {
                        path.set_extension("png");
                    }
                    write(s, &path, false);
                }
                Ok(None) => (),
                Err(error) => studio.message = Some(format!("Save dialog failed: {error}")),
            }
        },
    );
}

fn write(state: &mut State, path: &Path, overwrite: bool) {
    let Some(studio) = &mut state.studio else {
        return;
    };
    let Some(picture) = &studio.final_image else {
        return;
    };
    studio.overwrite = None;
    match save_png(path, &picture.png, overwrite) {
        Ok(()) => {
            studio.message = Some(format!(
                "Saved {}",
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
            ))
        }
        Err(error) if !overwrite && error.kind() == std::io::ErrorKind::AlreadyExists => {
            studio.overwrite = Some(path.to_owned())
        }
        Err(error) => studio.message = Some(format!("Save PNG failed: {error}")),
    }
}

pub(super) fn save_png(path: &Path, png: &[u8], overwrite: bool) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(png)?;
    if overwrite {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_gesture_commits_once_and_uses_normal_save_and_undo() {
        let mut state = State::default();
        state.tabs.new_untitled();
        let tab = state.tabs.active().unwrap();
        let original = tab.document.edit.text.clone();
        state.studio = Some(Session::new(tab.render_revision(), None, None));
        let mut tx = Tx::default();
        for yaw in [0.2, 0.3, 0.5] {
            edit_shot(&mut state, &mut tx, |shot| shot.yaw = yaw);
        }
        assert_eq!(state.tabs.active().unwrap().document.edit.text, original);
        persist_shot(&mut state, &mut tx);
        let tab = state.tabs.active_mut().unwrap();
        assert!(tab.document.is_dirty());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.scadence");
        tab.document.save_as(&path).unwrap();
        let saved = std::fs::read_to_string(path).unwrap();
        assert_eq!(
            model::read(&saved)
                .unwrap()
                .studio_settings()
                .unwrap()
                .camera
                .yaw,
            0.5
        );
        assert!(undo(&mut state, false, &mut tx));
        assert_eq!(state.tabs.active().unwrap().document.edit.text, original);
        assert!(undo(&mut state, true, &mut tx));
        assert_eq!(state.tabs.active().unwrap().document.edit.text, saved);
    }

    #[test]
    fn studio_fit_reframes_without_changing_the_angle_or_lighting() {
        let mut state = State::default();
        state.tabs.new_untitled();
        let revision = state.tabs.active().unwrap().render_revision();
        state.studio = Some(Session::new(revision, None, None));
        let mut tx = Tx::default();
        edit_shot(&mut state, &mut tx, |shot| {
            shot.yaw = 0.8;
            shot.pitch = 0.55;
            shot.light_box = LightBox::from_preset(LightPreset::Bright);
            shot.pan = [1., 0.5, 0.];
            shot.zoom = 2.;
        });
        persist_shot(&mut state, &mut tx);
        let before = state.studio.as_ref().unwrap().shot;
        let modeling_point = |tab: &crate::tabs::Tab| {
            crate::preview::Projection::current(tab, [800., 600.]).screen([4., 5., 6.])
        };
        let modeling = modeling_point(state.tabs.active().unwrap());
        fit_shot(&mut state, &mut tx);
        let expected = Shot {
            pan: [0.; 3],
            zoom: 1.,
            ..before
        };
        assert_eq!(state.studio.as_ref().unwrap().shot, expected);
        let tab = state.tabs.active().unwrap();
        let parsed = model::read(&tab.document.edit.text).unwrap();
        let mut restored = Shot::default();
        restored.load(parsed.studio_settings());
        assert_eq!(restored, expected);
        assert_eq!(modeling_point(tab), modeling);
        assert!(undo(&mut state, false, &mut tx));
        assert_eq!(state.studio.as_ref().unwrap().shot, before);
    }

    #[test]
    fn studio_drops_stale_render_even_after_returning_to_the_same_settings() {
        let mut studio = Session::new((1, (0, 0), 0, 0), None, None);
        let old = Job {
            serial: 1,
            version: 1,
            shot: studio.shot,
            quality: Quality::Final(StudioResolution::Hd),
        };
        studio.version = 3;
        assert!(!studio.complete(old, Err("device lost during an older preview".into())));
        assert!(studio.message.is_none());
        let current = Job {
            version: 3,
            serial: 2,
            ..old
        };
        assert!(studio.complete(current, Err("device unavailable".into())));
        assert_eq!(
            studio.message.as_deref(),
            Some("Studio: device unavailable")
        );
        assert!(studio.final_image.is_none());
    }

    #[test]
    fn studio_cancel_stale_and_failed_finals_never_publish() {
        let mut state = State::default();
        let mut studio = Session::new((1, (0, 0), 0, 0), None, None);
        let job = Job {
            serial: 1,
            version: studio.version,
            shot: studio.shot,
            quality: Quality::Final(StudioResolution::Hd),
        };
        studio.running = Some(job);
        studio.control = Some(Arc::new(RenderControl::default()));
        state.studio = Some(studio);
        cancel_render(&mut state, &mut Tx::default());
        let studio = state.studio.as_mut().unwrap();
        let frame = || Frame {
            width: 2,
            height: 1,
            rgba: vec![0; 8],
            png: Arc::from([]),
        };
        assert!(studio.receive(job, Ok(frame())));
        assert_eq!(studio.message.as_deref(), Some("Render canceled."));
        assert!(studio.final_image.is_none());
        studio.invalidate();
        assert!(!studio.receive(job, Ok(frame())));
        let current = Job {
            version: studio.version,
            ..job
        };
        assert!(studio.receive(current, Err("device admission refused 720p".into())));
        assert!(
            studio
                .message
                .as_deref()
                .unwrap()
                .contains("admission refused 720p")
        );
        assert!(studio.final_image.is_none());
        assert!(studio.receive(current, Ok(frame())));
        assert_eq!(studio.final_image.as_ref().unwrap().size, [2, 1]);
    }

    #[test]
    fn studio_copy_places_image_data_on_the_clipboard() {
        let mut studio = Session::new((1, (0, 0), 0, 0), None, None);
        let rgba = [52, 121, 183, 255, 0, 114, 173, 255];
        let image = studio.images.rgba(2, 1, rgba.to_vec());
        image.wait().unwrap();
        studio.final_image = Some(Picture {
            size: [2, 1],
            image,
            png: Arc::from([]),
        });
        let state = State {
            studio: Some(studio),
            ..State::default()
        };
        let clipboard = rune::clipboard::memory();
        let mut runtime =
            rune::Runtime::new(state, |_, _| col(), (100., 100.), rune::Env::new(true, 1.0));
        runtime.use_clipboard(&clipboard);
        runtime.frame(0.0);
        runtime.update(copy);
        let content = clipboard.content().unwrap();
        let copied = content
            .image()
            .expect("Studio should copy an image, not text");
        assert_eq!(copied.size(), (2, 1));
        let mut reader = png::Decoder::new(std::io::Cursor::new(copied.png()))
            .read_info()
            .unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        assert_eq!(&bytes[..info.buffer_size()], rgba);
    }

    #[test]
    fn studio_png_overwrite_requires_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.png");
        std::fs::write(&path, b"old").unwrap();
        let error = save_png(&path, b"new", false).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        save_png(&path, b"new", true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
    }
}
