use std::sync::Arc;

use rune::compose::{Compositor, Frame};
use rune_gpu::{self as gpu, util::DeviceExt};
use scadence_openscad::model::{SketchPlane, WorldPlane};
use scadence_viewport::Mesh;

use crate::State;

pub const SLOT: u32 = 1;
// Bound offscreen color + depth memory on very large displays.
const MAX_PREVIEW_SIDE: u32 = 4096;
const COLOR: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const DEPTH: gpu::TextureFormat = gpu::TextureFormat::Depth32Float;

#[derive(Clone, Copy, PartialEq)]
pub struct Framing {
    pub center: [f64; 3],
    pub radius: f64,
}

impl Framing {
    const EMPTY_SOLID: Self = Self {
        center: [0.; 3],
        radius: 10.,
    };
    pub const SKETCH: Self = Self {
        center: [0.0; 3],
        radius: 50.0,
    };
}

pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub framing: Option<Framing>,
    pub field_of_view: f32,
    pub appearance_open: bool,
    pan: [f64; 3],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -0.5,
            pitch: -0.65,
            zoom: 1.0,
            framing: None,
            field_of_view: 50.,
            appearance_open: false,
            pan: [0.; 3],
        }
    }
}

pub fn facing_plane(tab: &crate::tabs::Tab) -> Option<WorldPlane> {
    let forward = view_direction(&tab.camera);
    WorldPlane::ALL.into_iter().find(|plane| {
        let normal = plane.axes()[2];
        forward
            .into_iter()
            .zip(normal)
            .all(|(component, axis)| axis != 0. || component.abs() < 1e-5)
    })
}

fn view_direction(camera: &Camera) -> [f32; 3] {
    let (sy, cy) = camera.yaw.sin_cos();
    let (sp, cp) = camera.pitch.sin_cos();
    [sy * cp, cy * cp, sp]
}

pub fn plane_is_edge_on(tab: &crate::tabs::Tab, plane: WorldPlane) -> bool {
    view_direction(&tab.camera)
        .into_iter()
        .zip(plane.axes()[2])
        .map(|(a, b)| f64::from(a) * b)
        .sum::<f64>()
        .abs()
        < 0.05
}

pub fn face_plane(tab: &mut crate::tabs::Tab, existing: bool, attached: bool, plane: SketchPlane) {
    let aligned = facing_plane(tab) == Some(plane.orientation)
        && (!attached
            || view_direction(&tab.camera)
                .into_iter()
                .zip(plane.normal())
                .map(|(a, b)| f64::from(a) * b)
                .sum::<f64>()
                < -0.99999);
    let camera = &mut tab.camera;
    if !aligned {
        use std::f32::consts::{FRAC_PI_2, PI};
        [camera.yaw, camera.pitch] = match (plane.orientation, plane.reversed) {
            (WorldPlane::Xy, false) => [0., -FRAC_PI_2],
            (WorldPlane::Xy, true) => [0., FRAC_PI_2],
            (WorldPlane::Xz, false) => [0., 0.],
            (WorldPlane::Xz, true) => [PI, 0.],
            (WorldPlane::Yz, false) => [-FRAC_PI_2, 0.],
            (WorldPlane::Yz, true) => [FRAC_PI_2, 0.],
        };
    }
    camera.appearance_open = false;
    let frame = camera.framing.get_or_insert(Framing::SKETCH);
    if !existing {
        frame.center = plane.origin;
        camera.pan = [0.; 3];
    }
}

fn projection_angle(tab: &crate::tabs::Tab) -> f32 {
    if crate::modeling::workspace::editing(tab) {
        0.
    } else {
        tab.camera.field_of_view
    }
}

fn perspective_strength(degrees: f32, zoom: f32) -> f32 {
    // Dolly back below Fit; zoom in by magnifying so the eye cannot enter the model.
    0.84 * (degrees.clamp(0., 90.).to_radians() * 0.5).tan() * zoom.min(1.)
}

// Keep in sync with the near depth in preview_mesh.wgsl.
const NEAR_W: f64 = 0.02;

/// Camera transform shared by the sketch overlays and viewport tools.
#[derive(Clone, Copy)]
pub struct Projection {
    frame: Framing,
    size: [f32; 2],
    scale: f64,
    perspective: f64,
    sy: f64,
    cy: f64,
    sp: f64,
    cp: f64,
}

impl Projection {
    pub fn new(frame: Framing, yaw: f32, pitch: f32, zoom: f32, size: [f32; 2]) -> Self {
        let (sy, cy) = f64::from(yaw).sin_cos();
        let (sp, cp) = f64::from(pitch).sin_cos();
        Self {
            frame,
            size,
            scale: f64::from(0.42 * zoom * size[0].min(size[1]).max(1.0)) / frame.radius,
            perspective: 0.,
            sy,
            cy,
            sp,
            cp,
        }
    }

    fn with_angle(mut self, degrees: f32, zoom: f32) -> Self {
        self.perspective = f64::from(perspective_strength(degrees, zoom)) / self.frame.radius;
        self
    }

    pub fn current(tab: &crate::tabs::Tab, size: [f32; 2]) -> Self {
        let camera = &tab.camera;
        let mut frame = camera.framing.unwrap_or(Framing::SKETCH);
        for (center, offset) in frame.center.iter_mut().zip(camera.pan) {
            *center += offset;
        }
        Self::new(frame, camera.yaw, camera.pitch, camera.zoom, size)
            .with_angle(projection_angle(tab), camera.zoom)
    }

    fn pan_delta(self, [dx, dy]: [f32; 2]) -> [f64; 3] {
        let u = -f64::from(dx) / self.scale;
        let v = f64::from(dy) / self.scale;
        [
            self.cy * u - self.sp * self.sy * v,
            -self.sy * u - self.sp * self.cy * v,
            self.cp * v,
        ]
    }

    fn view_vector(self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let across = self.sy * x + self.cy * y;
        [
            self.cy * x - self.sy * y,
            self.cp * z - self.sp * across,
            self.cp * across + self.sp * z,
        ]
    }

    fn view_point(self, point: [f64; 3]) -> [f64; 3] {
        self.view_vector(std::array::from_fn(|i| point[i] - self.frame.center[i]))
    }

    fn weight(self, point: [f64; 3]) -> f64 {
        1. + self.perspective * self.view_point(point)[2]
    }

    pub fn screen(self, point: [f64; 3]) -> [f32; 2] {
        let [x, y, z] = self.view_point(point);
        let scale = self.scale / (1. + self.perspective * z).max(NEAR_W);
        let [w, h] = self.size;
        [w * 0.5 + (x * scale) as f32, h * 0.5 - (y * scale) as f32]
    }

    pub fn segment(self, mut ends: [[f64; 3]; 2]) -> Option<([[f64; 3]; 2], [f64; 2])> {
        let mut weights = ends.map(|p| self.weight(p));
        if weights.iter().all(|w| *w < NEAR_W) {
            return None;
        }
        for i in 0..2 {
            if weights[i] < NEAR_W {
                let other = 1 - i;
                let fraction = (NEAR_W - weights[i]) / (weights[other] - weights[i]);
                ends[i] =
                    std::array::from_fn(|j| ends[i][j] + (ends[other][j] - ends[i][j]) * fraction);
                weights[i] = NEAR_W;
            }
        }
        Some((ends, weights))
    }

    pub fn on_plane(self, point: [f32; 2], z: f64) -> Option<[f64; 2]> {
        self.on_sketch(
            point,
            SketchPlane {
                origin: [0., 0., z],
                ..Default::default()
            },
        )
    }

    pub fn on_sketch(self, point: [f32; 2], plane: SketchPlane) -> Option<[f64; 2]> {
        let ray = self.ray(point);
        let t = Self::sketch_depth(ray, plane)?;
        Some(plane.local(std::array::from_fn(|i| {
            ray.origin[i] + t * ray.direction[i]
        })))
    }

    pub fn sketch_depth(ray: crate::solid_mesh::Ray, plane: SketchPlane) -> Option<f64> {
        let n = plane.normal();
        let denominator: f64 = (0..3).map(|i| n[i] * ray.direction[i]).sum();
        if denominator.abs() < 0.05 {
            return None;
        }
        let numerator: f64 = (0..3)
            .map(|i| n[i] * (plane.origin[i] - ray.origin[i]))
            .sum();
        let t = numerator / denominator;
        (t >= ray.minimum).then_some(t)
    }

    pub fn world_per_pixel(self, at: [f64; 3]) -> f64 {
        self.weight(at).max(NEAR_W) / self.scale
    }

    pub fn ray(self, [x, y]: [f32; 2]) -> crate::solid_mesh::Ray {
        let [w, h] = self.size;
        let u = f64::from(x - w * 0.5) / self.scale;
        let v = f64::from(h * 0.5 - y) / self.scale;
        let forward = [self.sy * self.cp, self.cy * self.cp, self.sp];
        let across = [
            self.cy * u - self.sy * self.sp * v,
            -self.sy * u - self.cy * self.sp * v,
            self.cp * v,
        ];
        if self.perspective == 0. {
            return crate::solid_mesh::Ray {
                origin: std::array::from_fn(|i| self.frame.center[i] + across[i]),
                direction: forward,
                minimum: f64::NEG_INFINITY,
            };
        }
        let k = self.perspective;
        let direction: [f64; 3] = std::array::from_fn(|i| forward[i] + k * across[i]);
        let speed = direction.iter().map(|n| n * n).sum::<f64>().sqrt();
        crate::solid_mesh::Ray {
            origin: std::array::from_fn(|i| {
                self.frame.center[i] + (NEAR_W - 1.) * forward[i] / k + NEAR_W * across[i]
            }),
            direction: direction.map(|n| n / speed),
            minimum: 0.,
        }
    }

    /// Pull upward when a tool axis points directly at the camera.
    pub fn drag_axis(self, at: [f64; 3], direction: [f64; 3]) -> ([f64; 2], f64) {
        let (delta, rate) = self.screen_axis(at, direction);
        if delta[0].hypot(delta[1]) < 0.3 {
            self.screen_axis(at, [-self.sp * self.sy, -self.sp * self.cy, self.cp])
        } else {
            (delta, rate)
        }
    }

    /// Local projected movement and perspective rate along a world-space tool axis.
    pub fn screen_axis(self, at: [f64; 3], direction: [f64; 3]) -> ([f64; 2], f64) {
        let [x, y, z] = self.view_point(at);
        let [dx, dy, dz] = self.view_vector(direction);
        let w = (1. + self.perspective * z).max(NEAR_W);
        let rate = self.perspective * dz / w;
        (
            [
                (dx - x * rate) * self.scale / w,
                -(dy - y * rate) * self.scale / w,
            ],
            rate,
        )
    }
}

pub fn pan(tab: &mut crate::tabs::Tab, drag: &mut rune::Drag) {
    if drag.phase == rune::Phase::Down {
        drag.data_xy = [0.; 2];
        return;
    }
    if drag.cancelled {
        return;
    }
    let [x, y] = drag.data_xy;
    let delta = [drag.dx - x, drag.dy - y];
    drag.data_xy = [drag.dx, drag.dy];
    if delta == [0.; 2] {
        return;
    }
    tab.camera.framing.get_or_insert_with(|| {
        tab.preview.latest.as_ref().map_or_else(
            || {
                if tab.document.is_model() {
                    Framing::SKETCH
                } else {
                    Framing::EMPTY_SOLID
                }
            },
            |(_, mesh)| bounds(mesh),
        )
    });
    let offset = Projection::current(tab, [drag.w, drag.h]).pan_delta(delta);
    for (pan, delta) in tab.camera.pan.iter_mut().zip(offset) {
        *pan += delta;
    }
}

pub fn fit(tab: &mut crate::tabs::Tab) {
    tab.camera.zoom = 1.0;
    tab.camera.pan = [0.; 3];
    tab.camera.framing = if tab.document.is_model() {
        tab.preview.latest.as_ref().map(|(_, mesh)| bounds(mesh))
    } else {
        None
    };
}

#[derive(Default)]
pub struct Preview {
    gpu: Option<Scene>,
    models: Vec<Uploaded>,
    sketches: Option<UploadedSketches>,
}

struct UploadedSketches {
    revision: crate::tabs::RenderRevision,
    framing: Framing,
    buffer: Option<gpu::Buffer>,
    ranges: Vec<(String, Vec<std::ops::Range<u32>>)>,
}

struct Uploaded {
    mesh: Arc<Mesh>,
    buffer: gpu::Buffer,
    framing: Framing,
    visible: bool,
    edge_reference: bool,
    movie_ghost: bool,
    boolean_ghost: bool,
    accented: bool,
    selected_patches: Vec<usize>,
    accented_edges: Vec<u32>,
    hover_patch: Option<usize>,
    edges: Option<gpu::Buffer>,
}

impl Compositor<State> for Preview {
    fn render(&mut self, frame: &mut Frame<'_, State>) {
        let device = frame.device;
        let clear = frame.rt.clear_color();
        let Some(tab) = frame
            .rt
            .state
            .tabs
            .active()
            .filter(|tab| tab.document.is_scad() || tab.document.is_model())
        else {
            self.models.clear();
            self.sketches = None;
            frame.prepare_ui();
            frame
                .ui
                .draw_with(frame.encoder, frame.target, clear, &mut |_, _| {});
            return;
        };
        let visual = tab.document.is_model();
        #[cfg(feature = "solidcraft")]
        let studio = frame.rt.state.studio.as_ref();
        #[cfg(feature = "solidcraft")]
        let shot = studio.map(crate::studio::Session::shot);
        #[cfg(feature = "solidcraft")]
        let in_studio = shot.is_some();
        #[cfg(not(feature = "solidcraft"))]
        let in_studio = false;
        let Camera {
            yaw,
            pitch,
            zoom,
            framing,
            pan,
            ..
        } = tab.camera;
        let [_, _, width, height] = frame
            .rt
            .presented(if in_studio {
                "studio-preview"
            } else {
                "preview-surface"
            })
            .map_or([0.0, 0.0, 1.0, 1.0], |(rect, _)| rect);
        let size = preview_pixels(
            [width, height],
            frame.rt.input_scale(),
            device.limits().max_texture_dimension_2d,
        );
        let scene = self.gpu.get_or_insert_with(|| Scene::new(device, size));
        if scene.targets.size != size {
            scene.targets = Targets::new(
                device,
                size,
                &scene.camera,
                &scene.edge_layout,
                &scene.blit_layout,
            );
        }
        let framing = framing
            .or_else(|| {
                tab.preview.latest.as_ref().map(|(_, mesh)| {
                    self.models
                        .first()
                        .filter(|current| Arc::ptr_eq(&current.mesh, mesh))
                        .map_or_else(|| bounds(mesh), |current| current.framing)
                })
            })
            .unwrap_or(if visual {
                Framing::SKETCH
            } else {
                Framing::EMPTY_SOLID
            });
        #[cfg(feature = "solidcraft")]
        let framing = studio.map_or(framing, |studio| studio_framing(tab, studio));
        let drawables = tab
            .preview
            .bodies
            .iter()
            .map(|(id, mesh)| (Some(id), mesh, tab.preview.solids.get(id), false))
            .chain(
                tab.preview
                    .latest
                    .iter()
                    .filter(|_| !visual)
                    .map(|(_, mesh)| (None, mesh, None, true)),
            )
            .chain(
                tab.movie_visual
                    .meshes
                    .iter()
                    .map(|mesh| (None, mesh, None, false)),
            )
            .chain(
                crate::modeling::boolean_tool::meshes(tab)
                    .map(|draft| (None, &draft.mesh, Some(&draft.geometry), false)),
            )
            .chain(
                crate::modeling::extrude::mesh(tab)
                    .into_iter()
                    .chain(crate::modeling::edge_treatment::mesh(tab))
                    .map(|draft| (None, &draft.mesh, Some(&draft.geometry), false)),
            );
        let mut count = 0;
        let mut surfaces = Vec::new();
        let mut materials = Vec::new();
        for (body, mesh, surface, scad_preview) in drawables {
            #[cfg(feature = "solidcraft")]
            if let Some(studio) = studio {
                let Some(color) = body.and_then(|id| studio.viewport_color(id)) else {
                    continue;
                };
                // No drafts, guide strokes or selection effects in the Studio view.
                let Some(surface) = surface else { continue };
                if self
                    .models
                    .get(count)
                    .is_none_or(|model| !Arc::ptr_eq(&model.mesh, mesh) || model.framing != framing)
                {
                    let uploaded = upload(device, mesh, framing, Some(surface));
                    if count == self.models.len() {
                        self.models.push(uploaded);
                    } else {
                        self.models[count] = uploaded;
                    }
                }
                let model = &mut self.models[count];
                model.visible = true;
                model.boolean_ghost = false;
                model.selected_patches.clear();
                surfaces.push(None);
                let selected = body.is_some_and(|id| studio.selected(id));
                materials.push(u32::from_be_bytes([
                    if selected { 3 } else { 1 },
                    color[0],
                    color[1],
                    color[2],
                ]));
                count += 1;
                continue;
            }
            surfaces.push(surface.cloned());
            let surface = surface.map(Arc::as_ref);
            let movie_ghost = body.is_some_and(|id| tab.movie_visual.ghost.as_ref() == Some(id));
            let boolean_ghost = body.is_some_and(|id| {
                !tab.model_ui.hidden_bodies.contains(id)
                    && crate::modeling::boolean_tool::ghost(tab, id)
            });
            let edge_reference = movie_ghost
                || boolean_ghost
                || body.is_some_and(|id| {
                    !tab.model_ui.hidden_bodies.contains(id)
                        && crate::modeling::edge_treatment::replaces_body(tab, id)
                });
            let visible = !edge_reference
                && body.is_none_or(|id| {
                    ((!tab.movie_visual.focus && !tab.model_ui.hidden_bodies.contains(id))
                        || tab.movie_visual.reveal.as_ref() == Some(id))
                        && !crate::modeling::extrude::replaces_body(tab, id)
                        && !crate::modeling::boolean_tool::replaces(tab, id)
                });
            let extruding = crate::modeling::extrude::current(tab).is_some();
            let accented = scad_preview
                || body.is_some_and(|id| {
                    !extruding && !edge_reference && tab.model_ui.is_selected(id)
                });
            if let Some(current) = self.models.get_mut(count) {
                if !Arc::ptr_eq(&current.mesh, mesh) || current.framing != framing {
                    *current = upload(device, mesh, framing, surface);
                }
                current.visible = visible;
                current.accented = accented;
            } else {
                let mut uploaded = upload(device, mesh, framing, surface);
                uploaded.visible = visible;
                uploaded.accented = accented;
                self.models.push(uploaded);
            }
            let uploaded = &mut self.models[count];
            uploaded.edge_reference = edge_reference;
            uploaded.movie_ghost = movie_ghost;
            uploaded.boolean_ghost = boolean_ghost;
            uploaded.selected_patches.clear();
            uploaded.accented_edges.clear();
            uploaded.hover_patch = None;
            if let Some(id) = body
                && !accented
                && (visible || edge_reference)
            {
                use crate::modeling::solid_selection as selection;
                if visible && !extruding {
                    if let Some((surface, binding)) =
                        surface.zip(selection::picked_treatment(tab, id))
                    {
                        uploaded
                            .selected_patches
                            .extend(surface.treatment_patches(binding));
                    } else {
                        uploaded.selected_patches.extend(selection::faces(tab, id));
                        uploaded.selected_patches.sort_unstable();
                    }
                    uploaded.hover_patch = selection::hovered(tab, id);
                }
                if selection::has_edge_accent(tab, id)
                    && let Some(surface) = surface
                {
                    uploaded.accented_edges.extend(
                        selection::edge_segments(tab, id, surface).filter_map(|(edge, index)| {
                            selection::edge_accent(tab, id, edge).then_some(index)
                        }),
                    );
                }
            }
            if body.is_none()
                && !scad_preview
                && let Some((surface, binding)) =
                    surface.zip(crate::modeling::edge_treatment::edited_binding(tab))
            {
                uploaded
                    .selected_patches
                    .extend(surface.treatment_patches(binding));
            }
            materials.push(u32::from(accented));
            count += 1;
        }
        self.models.truncate(count);
        if let Some(revision) = tab.preview.sketch_revision.filter(|_| visual && !in_studio) {
            if self
                .sketches
                .as_ref()
                .is_none_or(|current| current.revision != revision || current.framing != framing)
            {
                self.sketches = Some(upload_sketches(
                    device,
                    revision,
                    framing,
                    &tab.preview.outline,
                ));
            }
        } else {
            self.sketches = None;
        }
        let sketch_draws = self
            .sketches
            .as_ref()
            .into_iter()
            .flat_map(|sketches| &sketches.ranges)
            .flat_map(|(id, ranges)| {
                ranges.iter().enumerate().filter_map(|(i, range)| {
                    crate::modeling::sketch_faces::fill_level(tab, id, i)
                        .map(|level| (range.clone(), level))
                })
            })
            .collect::<Vec<_>>();
        let radius = framing.radius;
        let origin = framing
            .center
            .map(|coordinate| (-coordinate / radius) as f32);
        let side = width.min(height).max(1.0);
        let fit = [side / width.max(1.0), side / height.max(1.0)];
        let [x, y, z] = origin;
        let pan = pan.map(|offset| (offset / radius) as f32);
        let step = minor_grid_step(radius, zoom) / radius;
        let grid = crate::modeling::workspace::grid_plane(tab);
        let grid_offset = grid.origin.map(|p| (p / radius) as f32);
        let [u, v, n] = grid.axes().map(|axis| axis.map(|n| n as f32));
        let grid_local = [u, v, n].map(|axis| {
            (0..3)
                .map(|i| axis[i] * (origin[i] + grid_offset[i] - pan[i]))
                .sum()
        });
        let axis_length = (3.4 / zoom).max(4.0);
        let perspective = perspective_strength(projection_angle(tab), zoom);
        let orbit = [yaw, pitch, zoom * 0.84, 2.0 / side];
        let origin_step = [x, y, z, step as f32];
        #[cfg(feature = "solidcraft")]
        let (orbit, fit, pan, perspective, origin_step) = if let Some(shot) = shot {
            let [focal, height_fit, perspective] = studio_lens([width, height], shot.zoom);
            let (sin, cos) = shot.light_box.rotation.to_radians().sin_cos();
            let light = [
                -0.4 * cos - 0.65 * sin,
                -0.4 * sin + 0.65 * cos,
                -0.65,
                shot.light_box.brightness.sqrt(),
            ];
            (
                [shot.yaw, -shot.pitch, focal, orbit[3]],
                [height_fit / width.max(1.), height_fit / height.max(1.)],
                shot.pan,
                perspective,
                light,
            )
        } else {
            (orbit, fit, pan, perspective, origin_step)
        };
        frame.prepare_ui();
        frame.queue.write_buffer(
            &scene.camera,
            0,
            bytemuck::cast_slice(&[
                orbit[0],
                orbit[1],
                orbit[2],
                orbit[3],
                origin_step[0],
                origin_step[1],
                origin_step[2],
                origin_step[3],
                fit[0],
                fit[1],
                axis_length,
                depth_scale(
                    std::array::from_fn(|i| origin[i] - pan[i]),
                    (step * 5.) as f32,
                    axis_length,
                )
                .min(depth_scale(grid_local, (step * 5.) as f32, axis_length)),
                pan[0],
                pan[1],
                pan[2],
                perspective,
                grid_offset[0],
                grid_offset[1],
                grid_offset[2],
                0.,
                u[0],
                u[1],
                u[2],
                0.,
                v[0],
                v[1],
                v[2],
                0.,
            ]),
        );
        {
            let mut pass = frame.encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("SCAD mesh, grid and axes with depth"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &scene.targets.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                        store: gpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &scene.targets.depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.0),
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&scene.draw);
            pass.set_bind_group(0, &scene.draw_group, &[]);
            for ((model, surface), &material) in self
                .models
                .iter()
                .zip(&surfaces)
                .zip(&materials)
                .filter(|((model, _), _)| model.visible)
            {
                pass.set_vertex_buffer(0, model.buffer.slice(..));
                let end = model.mesh.indices.len() as u32;
                // Draw selected patches in cyan without re-uploading their vertices.
                let mut first = 0;
                if let Some(surface) = surface {
                    for &patch in &model.selected_patches {
                        let range = &surface.patches[patch].vertices;
                        if first < range.start {
                            pass.draw(first..range.start, 0..1);
                        }
                        pass.draw(range.clone(), 1..2);
                        first = range.end;
                    }
                }
                if first < end {
                    pass.draw(first..end, material..material + 1);
                }
            }
            pass.set_pipeline(&scene.ghost);
            for model in self.models.iter().filter(|model| model.boolean_ghost) {
                pass.set_vertex_buffer(0, model.buffer.slice(..));
                pass.draw(0..model.mesh.indices.len() as u32, 0..1);
            }
            pass.set_pipeline(&scene.guides);
            pass.set_bind_group(0, &scene.draw_group, &[]);
            // Keep the coarse extent; each square is divided into five (see vs_guides).
            let half_grid = if perspective > 0. { 32 } else { 16 };
            if !in_studio {
                pass.draw(0..4 * (2 * half_grid * 5 + 1) + 6, 0..1);
            }
            if let Some(buffer) = self
                .sketches
                .as_ref()
                .and_then(|sketches| sketches.buffer.as_ref())
            {
                // A solid in front of the sketch masks the fill, not its UI outline.
                pass.set_pipeline(&scene.sketch);
                pass.set_vertex_buffer(0, buffer.slice(..));
                for (range, level) in sketch_draws {
                    pass.draw(range, level..level + 1);
                }
            }
        }
        {
            let mut pass = frame.encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("SCAD strokes tested against solid depth"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &scene.targets.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Load,
                        store: gpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &scene.targets.edge_group, &[]);
            // Keep selection strokes on top of the replacement mesh's ordinary edges.
            for accent in [false, true] {
                pass.set_pipeline(if accent {
                    &scene.accent_edges
                } else {
                    &scene.edges
                });
                for (model, surface) in self.models.iter().zip(&surfaces) {
                    if !(model.visible || accent && model.edge_reference) {
                        continue;
                    }
                    let (Some(surface), Some(buffer)) = (surface, &model.edges) else {
                        continue;
                    };
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    if model.visible && model.accented == accent
                        || accent && (model.movie_ghost || model.boolean_ghost)
                    {
                        pass.draw(0..6, surface.feature_edges.clone());
                    }
                    if accent && !model.accented {
                        for &edge in &model.accented_edges {
                            pass.draw(0..6, edge..edge + 1);
                        }
                        for &patch in &model.selected_patches {
                            pass.draw(0..6, surface.patches[patch].edges.clone());
                        }
                        if let Some(patch) = model.hover_patch
                            && !model.selected_patches.contains(&patch)
                        {
                            pass.draw(0..6, surface.patches[patch].edges.clone());
                        }
                    }
                }
            }
        }
        frame
            .ui
            .draw_with(frame.encoder, frame.target, clear, &mut |pass, site| {
                if site.mark != SLOT {
                    return;
                }
                let [x, y, width, height] = site.instance.rect;
                let [w, h] = site.size.map(|n| n as f32);
                let x = x - site.origin[0];
                let y = y - site.origin[1];
                if width <= 0.0
                    || height <= 0.0
                    || x < 0.0
                    || y < 0.0
                    || x + width > w + 0.5
                    || y + height > h + 0.5
                {
                    return;
                }
                if scene
                    .present
                    .as_ref()
                    .is_none_or(|(format, _)| *format != site.format)
                {
                    let pipeline = pipeline(
                        device,
                        "SCAD composite",
                        include_str!("preview_blit.wgsl"),
                        &scene.blit_layout,
                        &[],
                        site.format,
                        Draw::Blit,
                    );
                    scene.present = Some((site.format, pipeline));
                }
                let (_, pipeline) = scene.present.as_ref().unwrap();
                pass.set_viewport(x, y, width, height, 0.0, 1.0);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &scene.targets.blit_group, &[]);
                pass.draw(0..3, 0..1);
                pass.set_viewport(0.0, 0.0, w, h, 0.0, 1.0);
            });
    }

    fn release_gpu(&mut self) {
        *self = Self::default();
    }
}

fn depth_scale([x, y, z]: [f32; 3], step: f32, axis_length: f32) -> f32 {
    // Bound the guides in every camera orientation, not just the fitted mesh.
    let grid = (16.5 * step * std::f32::consts::SQRT_2).hypot(z);
    let axes = x.hypot(y).hypot(z) + axis_length;
    0.48 / grid.max(axes).max(1.0)
}

pub fn sketch_grid_step(tab: &crate::tabs::Tab) -> f64 {
    let camera = &tab.camera;
    minor_grid_step(
        camera.framing.unwrap_or(Framing::SKETCH).radius,
        camera.zoom,
    )
}

fn minor_grid_step(radius: f64, zoom: f32) -> f64 {
    // Pick a 1/2/5 major step and use its fifths for the visible minor grid.
    let desired = 0.15 * radius / f64::from(zoom);
    let decade = 10_f64.powf(desired.log10().floor());
    let factor = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .find(|factor| decade * factor >= desired)
        .unwrap_or(10.0);
    decade * factor / 5.
}

#[cfg(feature = "solidcraft")]
fn studio_lens([width, height]: [f32; 2], zoom: f32) -> [f32; 3] {
    let distance = (crate::studio_backend::DISTANCE_IN_SPANS * 2.) as f32 / zoom;
    let focal = 1. / ((crate::studio_backend::FOV * 0.5).tan() as f32 * distance);
    // Same vertical FOV and 16:9 composition as the final image, fitted to the viewport.
    [
        focal,
        (width * (9. / 16.)).min(height).max(1.),
        distance.recip(),
    ]
}

#[cfg(feature = "solidcraft")]
fn studio_projection(mut frame: Framing, shot: crate::studio::Shot, size: [f32; 2]) -> Projection {
    for (center, pan) in frame.center.iter_mut().zip(shot.pan) {
        *center += f64::from(pan) * frame.radius;
    }
    let [focal, height_fit, perspective] = studio_lens(size, shot.zoom);
    let mut projection = Projection::new(frame, shot.yaw, -shot.pitch, 1., size);
    projection.scale = f64::from(focal * height_fit * 0.5) / frame.radius;
    projection.perspective = f64::from(perspective) / frame.radius;
    projection
}

#[cfg(feature = "solidcraft")]
pub(crate) fn studio_pan(shot: &mut crate::studio::Shot, size: [f32; 2], delta: [f32; 2]) {
    let frame = Framing {
        center: [0.; 3],
        radius: 1.,
    };
    let offset = studio_projection(frame, *shot, size).pan_delta(delta);
    for (pan, offset) in shot.pan.iter_mut().zip(offset) {
        *pan += offset as f32;
    }
}

#[cfg(feature = "solidcraft")]
pub(crate) fn studio_pick<'a>(
    tab: &'a crate::tabs::Tab,
    studio: &crate::studio::Session,
    point: [f32; 2],
    size: [f32; 2],
) -> Option<&'a str> {
    let ray = studio_projection(studio_framing(tab, studio), studio.shot(), size).ray(point);
    let mut depth = f64::INFINITY;
    let mut picked = None;
    for (id, geometry) in &tab.preview.solids {
        if studio.viewport_color(id).is_some()
            && let Some(hit) = geometry.hit(ray, depth)
        {
            depth = hit.depth;
            picked = Some(id.as_str());
        }
    }
    picked
}

#[cfg(feature = "solidcraft")]
fn studio_framing(tab: &crate::tabs::Tab, studio: &crate::studio::Session) -> Framing {
    tab.preview
        .solids
        .iter()
        .filter_map(|(id, geometry)| {
            studio.viewport_color(id)?;
            geometry.aabb()
        })
        .reduce(|(lo, hi), (a, b)| {
            (
                std::array::from_fn(|i| lo[i].min(a[i])),
                std::array::from_fn(|i| hi[i].max(b[i])),
            )
        })
        .map_or(Framing::EMPTY_SOLID, |(lo, hi)| Framing {
            center: std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5),
            radius: ((0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt() * 0.5).max(0.005),
        })
}

pub fn bounds(mesh: &Mesh) -> Framing {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in &mesh.positions {
        for (i, v) in p.map(f64::from).into_iter().enumerate() {
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
    }
    let center: [f64; 3] = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
    let radius = (0..3)
        .map(|i| ((hi[i] - lo[i]) * 0.5).powi(2))
        .sum::<f64>()
        .sqrt();
    Framing { center, radius }
}

fn upload(
    device: &gpu::Device,
    mesh: &Arc<Mesh>,
    framing: Framing,
    surface: Option<&crate::solid_mesh::Geometry>,
) -> Uploaded {
    let Framing { center, radius } = framing;
    let order: Box<dyn Iterator<Item = (u32, [f32; 3])>> = if let Some(surface) = surface {
        let triangles = mesh.indices.as_chunks::<3>().0;
        Box::new(surface.order.iter().flat_map(move |&i| {
            triangles[i].into_iter().enumerate().map(move |(j, index)| {
                let normal = surface
                    .smooth_normals
                    .as_ref()
                    .map_or_else(|| mesh.normals[index as usize], |normals| normals[i][j]);
                (index, normal)
            })
        }))
    } else {
        Box::new(
            mesh.indices
                .iter()
                .map(|&index| (index, mesh.normals[index as usize])),
        )
    };
    let vertices: Vec<[f32; 6]> = order
        .map(|(index, [nx, ny, nz])| {
            let i = index as usize;
            let [x, y, z] = std::array::from_fn(|j| {
                ((f64::from(mesh.positions[i][j]) - center[j]) / radius) as f32
            });
            [x, y, z, nx, ny, nz]
        })
        .collect();
    let buffer = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
        label: Some("SCAD mesh vertices"),
        contents: bytemuck::cast_slice(&vertices),
        usage: gpu::BufferUsages::VERTEX,
    });
    let edges = surface.filter(|s| !s.edges.is_empty()).map(|surface| {
        let segments: Vec<_> = surface
            .edges
            .iter()
            .map(|edge| {
                let [a, b] = edge.segment.map(|p| {
                    std::array::from_fn::<_, 3, _>(|i| {
                        ((f64::from(p[i]) - center[i]) / radius) as f32
                    })
                });
                let [n, m] = edge.normals;
                [a, b, n, m]
            })
            .collect();
        device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Solid feature edges"),
            contents: bytemuck::cast_slice(&segments),
            usage: gpu::BufferUsages::VERTEX,
        })
    });
    Uploaded {
        mesh: Arc::clone(mesh),
        buffer,
        framing,
        visible: true,
        accented: false,
        edge_reference: false,
        movie_ghost: false,
        boolean_ghost: false,
        selected_patches: Vec::new(),
        accented_edges: Vec::new(),
        hover_patch: None,
        edges,
    }
}

fn upload_sketches(
    device: &gpu::Device,
    revision: crate::tabs::RenderRevision,
    framing: Framing,
    outlines: &[scadence_openscad::SketchOutline],
) -> UploadedSketches {
    use rune::shape::{Area, FillRule, Path};

    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut ranges = Vec::new();
    for outline in outlines {
        let Some(topology) = &outline.topology else {
            continue;
        };
        let faces = topology
            .faces()
            .into_iter()
            .map(|contours| {
                let mut path = Path::new();
                for contour in contours {
                    let Some((&start, rest)) = contour.split_first() else {
                        continue;
                    };
                    path = path.move_to(start.map(|v| v as f32));
                    for point in rest {
                        path = path.line_to(point.map(|v| v as f32));
                    }
                    path = path.close();
                }
                let area = Area::new(&path, FillRule::EvenOdd);
                let (points, triangles) = area.triangles();
                let start = vertices.len() as u32;
                vertices.extend(triangles.iter().flat_map(|&(indices, _)| {
                    indices.map(|i| {
                        let point = outline.plane.world(points[i].map(f64::from));
                        std::array::from_fn(|j| {
                            ((point[j] - framing.center[j]) / framing.radius) as f32
                        })
                    })
                }));
                start..vertices.len() as u32
            })
            .collect();
        ranges.push((outline.id.clone(), faces));
    }
    let buffer = (!vertices.is_empty()).then(|| {
        device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Sketch face fills"),
            contents: bytemuck::cast_slice(&vertices),
            usage: gpu::BufferUsages::VERTEX,
        })
    });
    UploadedSketches {
        revision,
        framing,
        buffer,
        ranges,
    }
}

fn preview_pixels(points: [f32; 2], scale: f32, device_limit: u32) -> [u32; 2] {
    let limit = MAX_PREVIEW_SIDE.min(device_limit) as f32;
    let scale = scale.min(limit / points[0].max(points[1]).max(1.));
    points.map(|points| (points * scale).round().max(1.) as u32)
}

struct Targets {
    size: [u32; 2],
    color: gpu::TextureView,
    depth: gpu::TextureView,
    edge_group: gpu::BindGroup,
    blit_group: gpu::BindGroup,
}

impl Targets {
    fn new(
        device: &gpu::Device,
        size: [u32; 2],
        camera: &gpu::Buffer,
        edge_layout: &gpu::BindGroupLayout,
        blit_layout: &gpu::BindGroupLayout,
    ) -> Self {
        let texture = |format, usage| {
            device
                .create_texture(&gpu::TextureDescriptor {
                    label: Some("SCAD preview target"),
                    size: gpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: gpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let color = texture(
            COLOR,
            gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = texture(
            DEPTH,
            gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::TEXTURE_BINDING,
        );
        let edge_group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: edge_layout,
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::TextureView(&depth),
                },
            ],
        });
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let blit_group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: blit_layout,
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: gpu::BindingResource::TextureView(&color),
                },
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: gpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            size,
            color,
            depth,
            edge_group,
            blit_group,
        }
    }
}

struct Scene {
    targets: Targets,
    camera: gpu::Buffer,
    draw: gpu::RenderPipeline,
    ghost: gpu::RenderPipeline,
    sketch: gpu::RenderPipeline,
    edges: gpu::RenderPipeline,
    accent_edges: gpu::RenderPipeline,
    guides: gpu::RenderPipeline,
    draw_group: gpu::BindGroup,
    edge_layout: gpu::BindGroupLayout,
    blit_layout: gpu::BindGroupLayout,
    present: Option<(gpu::TextureFormat, gpu::RenderPipeline)>,
}

impl Scene {
    fn new(device: &gpu::Device, size: [u32; 2]) -> Self {
        let camera = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("SCAD preview camera"),
            size: 112,
            usage: gpu::BufferUsages::UNIFORM | gpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, visibility, ty| gpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let camera_entry = |visibility| {
            entry(
                0,
                visibility,
                gpu::BindingType::Buffer {
                    ty: gpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            )
        };
        let draw_layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[camera_entry(gpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let draw_group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &draw_layout,
            entries: &[gpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let edge_layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                camera_entry(gpu::ShaderStages::VERTEX_FRAGMENT),
                entry(
                    1,
                    gpu::ShaderStages::FRAGMENT,
                    gpu::BindingType::Texture {
                        sample_type: gpu::TextureSampleType::Depth,
                        view_dimension: gpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let blit_layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    gpu::ShaderStages::FRAGMENT,
                    gpu::BindingType::Texture {
                        sample_type: gpu::TextureSampleType::Float { filterable: true },
                        view_dimension: gpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    gpu::ShaderStages::FRAGMENT,
                    gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let targets = Targets::new(device, size, &camera, &edge_layout, &blit_layout);
        let mesh = |label, style| {
            pipeline(
                device,
                label,
                include_str!("preview_mesh.wgsl"),
                &draw_layout,
                &[Some(gpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: gpu::VertexStepMode::Vertex,
                    attributes: &[
                        gpu::VertexAttribute {
                            format: gpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        gpu::VertexAttribute {
                            format: gpu::VertexFormat::Float32x3,
                            offset: 12,
                            shader_location: 1,
                        },
                    ],
                })],
                COLOR,
                style,
            )
        };
        let draw = mesh("SCAD mesh", Draw::Mesh);
        let ghost = mesh("Transparent Boolean tool body", Draw::Ghost);
        let sketch = pipeline(
            device,
            "Depth-tested sketch fills",
            include_str!("preview_mesh.wgsl"),
            &draw_layout,
            &[Some(gpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: gpu::VertexStepMode::Vertex,
                attributes: &[gpu::VertexAttribute {
                    format: gpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                }],
            })],
            COLOR,
            Draw::Sketch,
        );
        let guides = pipeline(
            device,
            "SCAD grid and world axes",
            include_str!("preview_mesh.wgsl"),
            &draw_layout,
            &[],
            COLOR,
            Draw::Guides,
        );
        let edge = |style| {
            pipeline(
                device,
                "Solid feature edges",
                include_str!("preview_mesh.wgsl"),
                &edge_layout,
                &[Some(gpu::VertexBufferLayout {
                    array_stride: 48,
                    step_mode: gpu::VertexStepMode::Instance,
                    attributes: &gpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3],
                })],
                COLOR,
                style,
            )
        };
        Self {
            targets,
            camera,
            draw,
            ghost,
            sketch,
            edges: edge(Draw::Edges),
            accent_edges: edge(Draw::AccentEdges),
            guides,
            draw_group,
            edge_layout,
            blit_layout,
            present: None,
        }
    }
}

enum Draw {
    Mesh,
    Ghost,
    Sketch,
    Edges,
    AccentEdges,
    Guides,
    Blit,
}

fn pipeline(
    device: &gpu::Device,
    label: &str,
    wgsl: &str,
    bind_group: &gpu::BindGroupLayout,
    buffers: &[Option<gpu::VertexBufferLayout<'_>>],
    format: gpu::TextureFormat,
    draw: Draw,
) -> gpu::RenderPipeline {
    let (vs, fs) = match draw {
        Draw::Guides => ("vs_guides", "fs_guides"),
        Draw::Sketch => ("vs_sketch", "fs_sketch"),
        Draw::Edges => ("vs_edge", "fs_edge"),
        Draw::AccentEdges => ("vs_edge_accent", "fs_edge_accent"),
        Draw::Ghost => ("vs", "fs_ghost"),
        _ => ("vs", "fs"),
    };
    let depth = matches!(draw, Draw::Mesh | Draw::Ghost | Draw::Guides | Draw::Sketch);
    let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
        label: Some(label),
        source: gpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(bind_group)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: gpu::VertexState {
            module: &shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers,
        },
        fragment: Some(gpu::FragmentState {
            module: &shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(gpu::ColorTargetState {
                format,
                blend: (!matches!(draw, Draw::Mesh))
                    .then_some(gpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: gpu::ColorWrites::ALL,
            })],
        }),
        primitive: gpu::PrimitiveState {
            topology: if matches!(draw, Draw::Guides) {
                gpu::PrimitiveTopology::LineList
            } else {
                gpu::PrimitiveTopology::TriangleList
            },
            cull_mode: matches!(draw, Draw::Ghost).then_some(gpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: depth.then(|| gpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(matches!(draw, Draw::Mesh)),
            depth_compare: Some(gpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_uses_physical_pixels_and_preserves_aspect_when_capped() {
        assert_eq!(preview_pixels([1240., 720.], 2., 8192), [2480, 1440]);
        assert_eq!(preview_pixels([1950., 980.], 2., 8192), [3900, 1960]);
        assert_eq!(preview_pixels([2500., 1250.], 2., 8192), [4096, 2048]);
        assert_eq!(preview_pixels([1800., 900.], 2., 2048), [2048, 1024]);
        assert_eq!(preview_pixels([0., 0.], 2., 8192), [1, 1]);
    }

    #[test]
    fn projection_picks_and_places_at_the_same_point_in_an_oblique_view() {
        let frame = Framing {
            center: [7., -4., 10.],
            radius: 23.,
        };
        for pitch in [-0.71, 0.42] {
            let projection = Projection::new(frame, 0.56, pitch, 1.3, [720., 500.]);
            let p = [-2.5, 8., 6.];
            let recovered = projection.on_plane(projection.screen(p), p[2]).unwrap();
            assert!((recovered[0] - p[0]).abs() < 1e-5 && (recovered[1] - p[1]).abs() < 1e-5);
            let one_up = projection.screen([p[0], p[1], p[2] + 1.]);
            assert!(
                (f64::from(one_up[1] - projection.screen(p)[1])
                    - projection.screen_axis(p, [0., 0., 1.]).0[1])
                    .abs()
                    < 2e-5
            );
        }
        let edge = Projection::new(frame, 0.4, 0., 1., [720., 500.]);
        assert!(edge.on_plane([100., 200.], 0.).is_none());
    }

    #[test]
    fn zooming_out_reduces_perspective_skew() {
        let frame = Framing::SKETCH;
        let width = |p: Projection, z| p.screen([10., 0., z])[0] - p.screen([-10., 0., z])[0];
        let front =
            |zoom| Projection::new(frame, 0., -std::f32::consts::FRAC_PI_2, zoom, [720., 500.]);
        assert_eq!(width(front(1.), 12.), width(front(1.), -12.));
        let ratio = |zoom| {
            let p = front(zoom).with_angle(50., zoom);
            width(p, 12.) / width(p, -12.)
        };
        assert!(ratio(1.) > 1.15 && (ratio(1.) - ratio(2.)).abs() < 1e-5);
        assert!(ratio(0.15) < 1.04 && ratio(0.15) < ratio(0.5));
    }

    #[test]
    fn perspective_ray_hits_the_projected_point_and_clips_behind_the_camera() {
        let frame = Framing {
            center: [4., -12., 3.],
            radius: 45.,
        };
        for angle in [1., 50., 90.] {
            let projection =
                Projection::new(frame, 0.3, -0.75, 1.8, [800., 500.]).with_angle(angle, 1.8);
            let world = [15., 7., 8.];
            let recovered = projection
                .on_plane(projection.screen(world), world[2])
                .unwrap();
            assert!(
                (recovered[0] - world[0]).abs() < 1e-5 && (recovered[1] - world[1]).abs() < 1e-5
            );
            let (axis, rate) = projection.screen_axis(world, [0., 0., 1.]);
            let a = projection.screen(world);
            let b = projection.screen([world[0], world[1], world[2] + 10.]);
            for i in 0..2 {
                assert!((f64::from(b[i] - a[i]) - axis[i] * 10. / (1. + rate * 10.)).abs() < 1e-4);
            }
        }
        let p = Projection::new(
            Framing::SKETCH,
            0.,
            -std::f32::consts::FRAC_PI_2,
            1.,
            [720., 500.],
        )
        .with_angle(90., 1.);
        assert!(p.on_plane([360., 250.], 80.).is_none());
        let ([a, b], weights) = p.segment([[0., 0., 0.], [0., 0., 80.]]).unwrap();
        assert_eq!(a[2], 0.);
        assert!(b[2] < 80. && (weights[1] - NEAR_W).abs() < 1e-8);
    }

    #[test]
    fn camera_pan_moves_the_view_in_screen_space() {
        let size = [900., 540.];
        let frame = Framing::SKETCH;
        let projection = Projection::new(frame, -0.5, -0.65, 1.3, size);
        let drag = [82., -53.];
        let shift = projection.pan_delta(drag);
        let moved = Projection::new(
            Framing {
                center: shift,
                ..frame
            },
            -0.5,
            -0.65,
            1.3,
            size,
        );
        let point = [17., -3., 5.];
        let before = projection.screen(point);
        let after = moved.screen(point);
        assert!(
            after
                .into_iter()
                .zip(before)
                .zip(drag)
                .all(|((a, b), d)| (a - b - d).abs() < 0.001)
        );
    }

    #[test]
    fn depth_range_covers_the_long_axes_and_grid() {
        let origin = [-0.44, -0.87, -0.22];
        let step = 0.2;
        let length = 4.0;
        let scale = depth_scale(origin, step, length);
        for position in [
            [origin[0] + length, origin[1], origin[2]],
            [16.5 * step, 16.5 * step, origin[2]],
        ] {
            let distance = position[0].hypot(position[1]).hypot(position[2]);
            assert!(scale * distance < 0.5);
        }
        assert!(scale * 4.0 < 0.5);
    }

    #[test]
    fn grid_uses_finer_world_steps_as_the_camera_zooms_in() {
        assert_eq!(minor_grid_step(100.0, 0.5), 10.);
        assert_eq!(minor_grid_step(100.0, 1.0), 4.);
        assert_eq!(minor_grid_step(100.0, 2.0), 2.);
    }
}
