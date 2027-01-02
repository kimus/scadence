use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use scadence_openscad::model::{MaterialPreset, StudioMaterial};
use scadence_studio_gpu::{Camera, OpaqueSurface, SMOOTH_SURFACE_PREFIX, srgb8_to_linear};
use solidcraft_engine::{
    geom::{Aabb3, MeshGeom},
    kernel::api::record::Vec3,
    render::{
        ProductScene,
        glass_model::GlassModel,
        job::{
            CancelToken, ImageHost, ImageRequest, JobId, JobOptions, Phase, StudioLighting, ToneMap,
        },
        stage::{Stage, StagePanel},
        transmission::Transmission,
    },
};

use crate::studio::{Quality, Shot};

pub struct Frame {
    pub png: Arc<[u8]>,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy)]
pub struct Job {
    pub serial: u64,
    pub version: u64,
    pub shot: Shot,
    pub quality: Quality,
}

#[derive(Clone, Default, PartialEq)]
pub struct Visibility {
    pub visible: BTreeSet<String>,
    pub materials: BTreeMap<String, StudioMaterial>,
    embedded_visible: bool,
}

impl Visibility {
    pub fn from_model(model: &scadence_openscad::model::Model) -> Self {
        let studio = model.studio_settings();
        let mut result = Self::default();
        for feature in model.bodies() {
            let id = &feature.body.id;
            if let Some(material) = model.studio_material(id) {
                result.materials.insert(id.clone(), material);
            }
            let visible = if let Some(studio) = studio {
                !studio.hidden_items.contains(id)
                    && (!feature.body.hidden || studio.shown_items.contains(id))
            } else {
                !feature.body.hidden
            };
            if visible {
                if matches!(
                    feature.geometry,
                    scadence_openscad::model::Geometry::Imported(_)
                ) {
                    result.embedded_visible = true;
                } else {
                    result.visible.insert(id.clone());
                }
            }
        }
        result
    }

    pub fn scene(&self, source: &ProductScene) -> Result<ProductScene, String> {
        if self.embedded_visible {
            return Err(
                "Studio cannot render embedded meshes yet. Hide them from this shot.".into(),
            );
        }
        let meshes: Vec<_> = source
            .meshes
            .iter()
            .filter(|body| self.visible.contains(&body.name))
            .cloned()
            .collect();
        if meshes.is_empty() {
            return Err("Studio needs at least one visible solid.".into());
        }
        let bounds = meshes.iter().fold(Aabb3::EMPTY, |bounds, body| {
            bounds.union(&body.mesh.bounds())
        });
        Ok(ProductScene { meshes, bounds })
    }
}

#[derive(Default)]
pub struct RenderControl {
    pub cancelled: AtomicBool,
    pub percent: AtomicU32,
}

type Request = (Job, Visibility, Arc<RenderControl>);

pub struct Worker {
    pub send: mpsc::Sender<Request>,
    pub receive: mpsc::Receiver<(Job, Result<Frame, String>)>,
    stop: Arc<AtomicBool>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Worker {
    pub fn spawn(source: String) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&stop);
        let (send, jobs) = mpsc::channel::<Request>();
        let (results, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("scadence-studio".into())
            .spawn(move || {
                let mut ready = None;
                while let Ok((job, visibility, control)) = jobs.recv() {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let resources = ready.get_or_insert_with(|| {
                        let scene = crate::solidcraft::studio_candidates(&source)?;
                        let host = scadence_studio_gpu::path::host().map_err(|error| {
                            format!("Studio could not open a GPU renderer: {error}")
                        })?;
                        Ok((scene, host))
                    });
                    let result = match resources {
                        Ok((scene, host)) => visibility.scene(scene).and_then(|shot| {
                            render(shot, host, job, &cancel, &control, &visibility.materials)
                        }),
                        Err(error) => Err(String::clone(error)),
                    };
                    if results.send((job, result)).is_err() {
                        break;
                    }
                }
                if let Some(Ok((_, host))) = ready {
                    host.close(Duration::from_secs(2));
                }
            })
            .map_err(|error| format!("Could not start Studio: {error}"))?;
        Ok(Self {
            send,
            receive,
            stop,
        })
    }
}

pub(crate) const DISTANCE_IN_SPANS: f64 = 1.9;
pub(crate) const FOV: f64 = 0.55;

pub(crate) fn background(light_box: crate::studio::LightBox) -> [u8; 3] {
    let gain = if light_box.preset == scadence_openscad::model::LightPreset::Dark {
        0.38
    } else {
        1.10
    };
    light_box.color.map(|channel| {
        (f32::from(channel) * gain * light_box.brightness.sqrt())
            .round()
            .min(255.) as u8
    })
}

fn settings(
    scene: &ProductScene,
    shot: Shot,
    quality: Quality,
) -> Result<(ImageRequest, JobOptions), String> {
    let (a, b) = (scene.bounds.min, scene.bounds.max);
    let center = [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5];
    let span = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2))
        .sqrt()
        .max(0.01);
    let target: [f64; 3] = std::array::from_fn(|i| center[i] + f64::from(shot.pan[i]) * span * 0.5);
    let camera: Camera = serde_json::from_value(serde_json::json!({"up":"z","target":target,"distance":span * DISTANCE_IN_SPANS / f64::from(shot.zoom),"fov":FOV,"yaw":shot.yaw,"pitch":shot.pitch,"roll":0})).map_err(|error| error.to_string())?;
    let (width, height, samples) = quality.size();
    let light_box = shot.light_box;
    let (environment, key_radiance) =
        if light_box.preset == scadence_openscad::model::LightPreset::Dark {
            ([0.21, 0.22, 0.25], [11., 10., 9.])
        } else {
            ([0.46, 0.48, 0.52], [7.0, 6.8, 6.5])
        };
    let background = background(light_box);
    // Keep a white component in the lamps so a saturated box doesn't erase the filament color.
    let rgb = light_box.color.map(srgb8_to_linear);
    let peak = rgb.into_iter().fold(0., f64::max);
    let tint = if peak > 0. {
        rgb.map(|channel| 0.50 + 0.50 * (channel / peak).sqrt())
    } else {
        [1.; 3]
    };
    let tinted = |rgb: [f64; 3]| std::array::from_fn::<_, 3, _>(|i| rgb[i] * tint[i]);
    // Keep the softbox beyond the viewport's left edge at every orbit angle.
    let (right, up, back) = camera.basis();
    let (sin, cos) = f64::from(light_box.rotation).to_radians().sin_cos();
    let (right, up) = (right * cos + up * sin, up * cos - right * sin);
    let center = Vec3::new(center[0], center[1], center[2]);
    let key = center + (right * -1.32 + up * 0.78 + back * 0.60) * span;
    let rim = center + (right * 1.80 + up * 0.80 - back * 0.72) * span;
    let u = right * (0.18 * span);
    let v = up * (0.43 * span);
    let xyz = |p: Vec3| [p.x, p.y, p.z];
    let lighting: StudioLighting = serde_json::from_value(serde_json::json!({
        "environment":tinted(environment),
        "area_lights":[
            {"center":xyz(key),"u":xyz(-u),"v":xyz(v),"radiance":tinted(key_radiance)},
            {"center":xyz(rim),"u":xyz(u),"v":xyz(v),"radiance":tinted([6.,6.7,7.8])}
        ]
    }))
    .map_err(|error| error.to_string())?;
    Ok((
        ImageRequest {
            camera,
            width,
            height,
            background,
            transparent_background: false,
            integrator: Default::default(),
            raytrace: None,
            environment: None,
            textures: None,
            studio_weights: None,
        },
        JobOptions {
            samples,
            lighting: Some(lighting),
            exposure_ev: f64::from(light_box.brightness).log2(),
            tone_map: ToneMap::AcesFitted,
            no_previews: true,
            ..Default::default()
        },
    ))
}

fn stage(scene: &mut ProductScene, color: [u8; 3]) -> Result<(), String> {
    let (a, b) = (scene.bounds.min, scene.bounds.max);
    let size = (b.x - a.x).max(b.y - a.y).max(b.z - a.z).max(0.01);
    let gap = (size * 0.0001).max(0.0001);
    // Leave optical clearance below the lowest solid; this plane never enters the CAD model.
    let floor = StagePanel {
        id: "studio-floor".into(),
        center_mm: [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, a.z - gap],
        half_u_mm: [(size * 32.).min(1.0e6), 0., 0.],
        half_v_mm: [0., (size * 32.).min(1.0e6), 0.],
        reflectance_linear: color.map(srgb8_to_linear),
    };
    Stage::new(vec![floor])
        .and_then(|stage| stage.append_to(scene, &CancelToken::default()))
        .map_err(|error| error.to_string())
}

fn apply_materials(
    scene: &mut ProductScene,
    materials: &BTreeMap<String, StudioMaterial>,
) -> Result<(), String> {
    for body in &mut scene.meshes {
        let material = materials.get(&body.name).copied().unwrap_or_default();
        let (color, roughness, transparency) = crate::studio::appearance(material);
        let [r, g, b] = color.0.map(srgb8_to_linear);
        body.color = color.0;
        body.surface = Some(
            OpaqueSurface::new(Vec3::new(r, g, b), 0.0, f64::from(roughness), 1.28)
                .map_err(|error| error.to_string())?,
        );
        body.faces.clear();
        body.opacity = 1.0;
        body.transmission = if transparency > 0. {
            let density = 0.008 + 0.11 * f64::from(1.0 - transparency).powi(2);
            let [r, g, b] = [r, g, b].map(|channel| (1.0 - channel) * density + 0.001);
            // Roughness controls the optical interface too. Keep refraction readable even at the matte end.
            let glass = GlassModel {
                roughness: f64::from(roughness) * 0.45,
                ..Default::default()
            };
            Some(
                Transmission::new(Vec3::new(r, g, b), None)
                    .and_then(|value| value.with_model(glass))
                    .map_err(|error| error.to_string())?
                    .with_shadow_transmission(false),
            )
        } else {
            None
        };
        if material.preset != MaterialPreset::PrintedPlastic {
            // GPU scene identity includes these render-only names, so finish changes cannot reuse old shading data.
            body.name.insert_str(0, SMOOTH_SURFACE_PREFIX);
        }
    }
    Ok(())
}

fn render(
    mut scene: ProductScene,
    host: &ImageHost,
    job: Job,
    stop: &AtomicBool,
    control: &RenderControl,
    materials: &BTreeMap<String, StudioMaterial>,
) -> Result<Frame, String> {
    if control.cancelled.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
        return Err("Studio render canceled".into());
    }
    let (request, options) = settings(&scene, job.shot, job.quality)?;
    apply_materials(&mut scene, materials)?;
    stage(&mut scene, job.shot.light_box.color)?;
    let handle = host
        .submit_with_options(
            JobId {
                session: 1,
                generation: 1,
                serial: job.serial,
            },
            1,
            scene,
            request,
            options,
        )
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let status = handle.status().map_err(|error| error.to_string())?;
        if status.progress.phase == Phase::Completed {
            let frame = handle
                .frame()
                .map_err(|error| error.to_string())?
                .ok_or("Studio renderer returned no image")?;
            let frame = decode(Arc::from(frame.png()))?;
            let (width, height, _) = job.quality.size();
            if (frame.width, frame.height) != (width, height) {
                return Err(format!(
                    "Studio returned {} × {} instead of the requested {width} × {height}.",
                    frame.width, frame.height
                ));
            }
            return Ok(frame);
        }
        if status.progress.phase.terminal() {
            return Err(status.error.map_or_else(
                || "Studio render was canceled.".into(),
                |error| error.to_string(),
            ));
        }
        if status.progress.phase == Phase::Running && status.progress.total > 0 {
            let percent = status.progress.done.saturating_mul(100) / status.progress.total;
            control
                .percent
                .fetch_max(percent.min(99) as u32, Ordering::Relaxed);
        } else if status.progress.phase == Phase::Encoding {
            control.percent.store(99, Ordering::Relaxed);
        }
        if stop.load(Ordering::Relaxed)
            || control.cancelled.load(Ordering::Relaxed)
            || Instant::now() >= deadline
        {
            let _ = handle.cancel();
            let _ = handle.wait_timeout(Duration::from_secs(5));
            return Err("Studio render stopped before it finished.".into());
        }
        std::thread::sleep(Duration::from_millis(32));
    }
}

fn decode(png: Arc<[u8]>) -> Result<Frame, String> {
    let mut reader = png::Decoder::new(Cursor::new(&*png))
        .read_info()
        .map_err(|error| error.to_string())?;
    let mut rgba = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("Studio PNG is too large")?
    ];
    let info = reader
        .next_frame(&mut rgba)
        .map_err(|error| error.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err("Studio renderer returned an unexpected PNG format.".into());
    }
    rgba.truncate(info.buffer_size());
    Ok(Frame {
        png,
        rgba,
        width: info.width,
        height: info.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/solidcraft/studio.scadence");

    fn visible_fixture() -> ProductScene {
        let model = scadence_openscad::model::read(FIXTURE).unwrap();
        Visibility::from_model(&model)
            .scene(&crate::solidcraft::studio_candidates(FIXTURE).unwrap())
            .unwrap()
    }

    #[test]
    fn studio_visibility_reuses_meshes_and_frames_the_shot_only() {
        use scadence_openscad::model::{self, StudioSettings};
        let original = model::read(FIXTURE).unwrap();
        let candidates = crate::solidcraft::studio_candidates(FIXTURE).unwrap();
        assert_eq!(candidates.meshes.len(), 3);
        let shot = Visibility::from_model(&original)
            .scene(&candidates)
            .unwrap();
        assert_eq!(shot.meshes.len(), 2);
        assert!(shot.bounds.max.x < 99.);
        let settings = StudioSettings {
            hidden_items: ["print".into()].into(),
            shown_items: ["hidden".into()].into(),
            ..Default::default()
        };
        let (range, value) = original.studio_edit(FIXTURE, &settings).unwrap();
        let mut edited = FIXTURE.to_owned();
        edited.replace_range(range, &value);
        let modified = model::read(&edited).unwrap();
        assert_eq!(
            original.geometry_source(FIXTURE),
            modified.geometry_source(&edited)
        );
        let shot = Visibility::from_model(&modified)
            .scene(&candidates)
            .unwrap();
        assert_eq!(shot.meshes.len(), 2);
        assert!(shot.bounds.max.x > 99.);
        assert!(shot.meshes.iter().all(|body| {
            candidates
                .meshes
                .iter()
                .any(|old| Arc::ptr_eq(&body.mesh, &old.mesh))
        }));
        assert!(modified.feature("hidden").unwrap().body.hidden);
        assert!(!modified.feature("print").unwrap().body.hidden);
        let temp = tempfile::tempdir().unwrap();
        let mut bytes = Vec::new();
        for (name, source) in [("before", FIXTURE), ("after", edited.as_str())] {
            let input = temp.path().join(format!("{name}.scadence"));
            let output = temp.path().join(format!("{name}.stl"));
            std::fs::write(&input, source).unwrap();
            crate::export::run_cli([
                input.into_os_string(),
                "--output".into(),
                output.clone().into_os_string(),
            ])
            .unwrap();
            bytes.push(std::fs::read(output).unwrap());
        }
        assert_eq!(bytes[0], bytes[1]);
    }

    #[test]
    fn studio_preview_and_final_share_the_same_scene_settings() {
        let scene = visible_fixture();
        let shot = Shot {
            yaw: 0.41,
            pitch: -0.22,
            zoom: 1.6,
            pan: [0.2, -0.3, 0.1],
            light_box: crate::studio::LightBox {
                color: [75, 96, 180],
                brightness: 0.5,
                ..Shot::default().light_box
            },
        };
        let (preview, mut low) = settings(&scene, shot, Quality::Preview).unwrap();
        let (final_image, high) =
            settings(&scene, shot, Quality::Final(Default::default())).unwrap();
        let (unzoomed, _) = settings(&scene, Shot { zoom: 1.0, ..shot }, Quality::Preview).unwrap();
        assert!(
            (preview.camera.distance * f64::from(shot.zoom) - unzoomed.camera.distance).abs()
                < 1e-8
        );
        let (unpanned, unpanned_options) = settings(
            &scene,
            Shot {
                pan: [0.; 3],
                ..shot
            },
            Quality::Preview,
        )
        .unwrap();
        assert_ne!(preview.camera.target, unpanned.camera.target);
        assert_eq!(low.lighting, unpanned_options.lighting);
        assert_eq!((preview.width, preview.height), (480, 270));
        assert_eq!((final_image.width, final_image.height), (1920, 1080));
        assert_eq!(preview.background, final_image.background);
        assert_eq!(low.exposure_ev, -1.0);
        assert!(preview.background[2] > preview.background[0]);
        let (_, brighter) = settings(
            &scene,
            Shot {
                light_box: crate::studio::LightBox {
                    brightness: 2.,
                    ..shot.light_box
                },
                ..shot
            },
            Quality::Preview,
        )
        .unwrap();
        assert_eq!(brighter.exposure_ev, 1.0);
        assert_eq!(low.lighting, brighter.lighting);
        let (_, neutral) = settings(
            &scene,
            Shot {
                light_box: crate::studio::LightBox {
                    color: [180; 3],
                    ..shot.light_box
                },
                ..shot
            },
            Quality::Preview,
        )
        .unwrap();
        assert_ne!(low.lighting, neutral.lighting);
        let (rotated, rotated_options) = settings(
            &scene,
            Shot {
                light_box: crate::studio::LightBox {
                    rotation: 90.,
                    ..shot.light_box
                },
                ..shot
            },
            Quality::Preview,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(rotated.camera).unwrap(),
            serde_json::to_value(preview.camera).unwrap()
        );
        assert_ne!(low.lighting, rotated_options.lighting);
        assert_eq!(
            serde_json::to_value(preview.camera).unwrap(),
            serde_json::to_value(final_image.camera).unwrap()
        );
        assert!(!preview.transparent_background && !final_image.transparent_background);
        assert!(low.samples < high.samples);
        low.samples = high.samples;
        assert_eq!(low, high);
    }

    #[test]
    fn studio_floor_sits_below_the_solid_without_becoming_a_product_body() {
        let source = visible_fixture();
        let mut staged = source.clone();
        let color = [32, 96, 180];
        stage(&mut staged, color).unwrap();
        assert_eq!(staged.meshes.len(), source.meshes.len() + 1);
        let floor = staged.meshes.last().unwrap();
        assert_eq!(floor.name, "__render_stage__/studio-floor");
        assert!(floor.transmission.is_none());
        assert_eq!(floor.color, color);
        assert!(
            floor
                .mesh
                .positions
                .iter()
                .all(|p| p.z < source.bounds.min.z)
        );
        assert!(
            staged
                .meshes
                .iter()
                .zip(source.meshes)
                .all(|(a, b)| Arc::ptr_eq(&a.mesh, &b.mesh))
        );
    }

    #[test]
    #[ignore = "requires a native Studio GPU"]
    fn studio_renders_mixed_printed_and_smooth_materials() {
        use scadence_openscad::model::StudioColor;
        let source = visible_fixture();
        let host = scadence_studio_gpu::path::host().unwrap();
        let stop = AtomicBool::new(false);
        let print = StudioMaterial {
            color: Some(StudioColor([67, 180, 216])),
            transparency: Some(0.65),
            roughness: Some(0.20),
            ..Default::default()
        };
        let backdrop = StudioMaterial {
            preset: MaterialPreset::Matte,
            color: Some(StudioColor([231, 178, 48])),
            ..Default::default()
        };
        let mut materials =
            BTreeMap::from([("print".into(), print), ("backdrop".into(), backdrop)]);
        let shot = Shot {
            yaw: 0.,
            pitch: 0.17,
            ..Default::default()
        };
        let job = |serial, quality| Job {
            serial,
            version: 1,
            shot,
            quality,
        };
        let control = RenderControl::default();
        let final_quality = Quality::Final(Default::default());
        let printed = render(
            source.clone(),
            &host,
            job(1, final_quality),
            &stop,
            &control,
            &materials,
        )
        .unwrap();
        materials.insert(
            "print".into(),
            StudioMaterial {
                preset: MaterialPreset::Matte,
                ..print
            },
        );
        let smooth = render(
            source.clone(),
            &host,
            job(2, final_quality),
            &stop,
            &control,
            &materials,
        )
        .unwrap();
        materials.insert("print".into(), print);
        let again = render(
            source.clone(),
            &host,
            job(3, final_quality),
            &stop,
            &control,
            &materials,
        )
        .unwrap();
        let preview = render(
            source,
            &host,
            job(4, Quality::Preview),
            &stop,
            &control,
            &materials,
        )
        .unwrap();
        assert_ne!(printed.rgba, smooth.rgba);
        assert_eq!(printed.rgba, again.rgba);
        assert!(printed.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        if let Some(output) = std::env::var_os("SCADENCE_STUDIO_WORKSPACE_GPU_OUT") {
            let output = std::path::PathBuf::from(output);
            for (file, frame) in [
                ("printed.png", printed),
                ("smooth.png", smooth),
                ("preview.png", preview),
            ] {
                std::fs::write(output.join(file), &frame.png).unwrap();
            }
        }
        assert!(host.close(Duration::from_secs(5)));
    }

    #[test]
    fn studio_png_decodes_to_the_exact_pixels_used_for_image_copy() {
        let pixels = [17, 81, 146, 255, 31, 108, 107, 255];
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        let frame = decode(Arc::from(bytes.clone())).unwrap();
        assert_eq!((frame.width, frame.height), (2, 1));
        assert_eq!(frame.rgba, pixels);
        assert_eq!(&*frame.png, bytes);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.png");
        crate::studio::save_png(&path, &frame.png, false).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        assert!(decode(Arc::from(b"not a PNG".as_slice())).is_err());
    }
}
