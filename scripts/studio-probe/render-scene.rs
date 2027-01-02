//! Small GPU probe. Input is a native mesh snapshot from `capture_studio_probe_scene`.
use std::{error::Error, fs, path::PathBuf, sync::Arc, time::Duration};

use solidcraft_geom::{Aabb3, Mesh, MeshGeom};
use solidcraft_kernel_api::record::Vec3;
use solidcraft_render::{
    ProductMesh, ProductScene,
    job::{ImageRequest, JobId, JobOptions, Phase, StudioLighting, ToneMap},
    transmission::Transmission,
};
use solidcraft_viewport::surface::{OpaqueSurface, srgb8_to_linear};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("expected native scene JSON")?;
    let out = PathBuf::from(args.next().ok_or("expected output directory")?);
    let meshes: Vec<(String, Mesh)> = serde_json::from_slice(&fs::read(path)?)?;
    let mut scene = ProductScene {
        meshes: Vec::new(),
        bounds: Aabb3::EMPTY,
    };
    for (name, mesh) in meshes {
        let color = match name.as_str() {
            "print" => [67, 180, 216],
            // A contrasting rear part makes actual transmission visible in the crop.
            "backdrop" => [231, 178, 48],
            _ => return Err(format!("unexpected body {name}").into()),
        };
        scene.bounds = scene.bounds.union(&mesh.bounds());
        let [r, g, b] = color.map(srgb8_to_linear);
        scene.meshes.push(ProductMesh {
            name,
            mesh: Arc::new(mesh),
            color,
            opacity: 1.0,
            surface: Some(OpaqueSurface::new(Vec3::new(r, g, b), 0.0, 0.5, 1.28)?),
            transmission: None,
            faces: vec![],
        });
    }
    let host = solidcraft_gpu::path::host()?;
    let rendered = render(&host, scene, out);
    if !host.close(Duration::from_secs(5)) {
        eprintln!("GPU worker did not close within five seconds");
    }
    rendered
}

fn render(
    host: &solidcraft_render::job::ImageHost,
    scene: ProductScene,
    out: PathBuf,
) -> Result<(), Box<dyn Error>> {
    let lighting: StudioLighting = serde_json::from_str(
        r#"{
        "environment":[0.32,0.36,0.41],
        "area_lights":[{"center":[-25,-35,31],"u":[-9,7,0],"v":[7,9,10],"radiance":[5,4.7,4.3]}]
    }"#,
    )?;
    let camera = serde_json::from_str(
        r#"{
        "up":"z","target":[0,0,12],"distance":72,"fov":0.58,"yaw":0,"pitch":0.17,"roll":0
    }"#,
    )?;
    let finish = if std::env::var_os("SOLIDCRAFT_STUDIO_PRINT_PROBE").is_some() {
        "printed"
    } else {
        "plain"
    };
    let mut serial = 0;
    for width in [480, 1920] {
        for material in ["opaque", "transmissive"] {
            let mut scene = scene.clone();
            if material == "transmissive" {
                let print = scene
                    .meshes
                    .iter_mut()
                    .find(|body| body.name == "print")
                    .ok_or("missing print")?;
                print.transmission = Some(
                    Transmission::new(Vec3::new(0.043, 0.011, 0.004), None)?
                        .with_shadow_transmission(false),
                );
            }
            let request = ImageRequest {
                camera,
                width,
                height: width * 9 / 16,
                background: [32, 36, 45],
                transparent_background: false,
                integrator: Default::default(),
                raytrace: None,
                environment: None,
                textures: None,
                studio_weights: None,
            };
            let options = JobOptions {
                samples: 64,
                lighting: Some(lighting),
                tone_map: ToneMap::AcesFitted,
                no_previews: true,
                ..Default::default()
            };
            serial += 1;
            let name = format!("{material}-{width}-{finish}");
            eprintln!("Rendering {name}");
            let job = host.submit_with_options(
                JobId {
                    session: 1,
                    serial,
                    generation: 1,
                },
                1,
                scene,
                request,
                options,
            )?;
            let status = job.wait_timeout(Duration::from_secs(150))?;
            if status.progress.phase != Phase::Completed {
                return Err(format!("{name} failed: {:?}", status.error).into());
            }
            let frame = job.frame()?.ok_or("completed without a frame")?;
            fs::write(out.join(format!("{name}.png")), frame.png())?;
        }
    }
    Ok(())
}
