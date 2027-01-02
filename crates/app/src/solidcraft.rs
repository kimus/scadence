//! Preferred native modeling backend, with an explicit strict mode and optional CLI probes.
#[cfg(feature = "solidcraft")]
mod cache;
#[cfg(feature = "solidcraft")]
mod direct;
#[cfg(feature = "solidcraft")]
pub(crate) use direct::{repairable_preview, studio_candidates};
#[cfg(feature = "solidcraft")]
mod native;
mod translate;

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use scadence_openscad::{Rendered, TrackedRender};
use scadence_viewport::Mesh;
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub(super) enum PreviewEngine {
    Cli,
    #[cfg(feature = "solidcraft")]
    Cached,
    #[cfg(feature = "solidcraft")]
    InProcess {
        warm: bool,
    },
    #[cfg(feature = "solidcraft")]
    Direct {
        warm: bool,
    },
}

impl PreviewEngine {
    fn preview_status(self) -> &'static str {
        match self {
            Self::Cli => "SolidCraft experimental preview",
            #[cfg(feature = "solidcraft")]
            Self::Cached => "SolidCraft experimental preview · SolidCraft only · cached",
            #[cfg(feature = "solidcraft")]
            Self::InProcess { .. } => "SolidCraft experimental preview · in process",
            #[cfg(feature = "solidcraft")]
            Self::Direct { warm: false } => "SolidCraft experimental preview · SolidCraft only",
            #[cfg(feature = "solidcraft")]
            Self::Direct { warm: true } => {
                "SolidCraft experimental preview · SolidCraft only · warm session"
            }
        }
    }

    pub(super) fn draft_status(self) -> &'static str {
        match self {
            Self::Cli => "SolidCraft experimental draft",
            #[cfg(feature = "solidcraft")]
            Self::Cached => "SolidCraft cached viewport",
            #[cfg(feature = "solidcraft")]
            Self::InProcess { warm: false } => "SolidCraft experimental draft · in process",
            #[cfg(feature = "solidcraft")]
            Self::InProcess { warm: true } => "SolidCraft experimental draft · warm session",
            #[cfg(feature = "solidcraft")]
            Self::Direct { warm: false } => "SolidCraft experimental draft · SolidCraft only",
            #[cfg(feature = "solidcraft")]
            Self::Direct { warm: true } => {
                "SolidCraft experimental draft · warm session · SolidCraft only"
            }
        }
    }
}

enum Engine {
    Cli(OsString),
    #[cfg(feature = "solidcraft")]
    InProcess,
}

impl Engine {
    fn active() -> Option<Self> {
        #[cfg(feature = "solidcraft")]
        if std::env::var_os("SCADENCE_SOLIDCRAFT_NATIVE").as_deref() == Some(OsStr::new("1")) {
            return Some(Self::InProcess);
        }
        std::env::var_os("SCADENCE_SOLIDCRAFT_CLI").map(Self::Cli)
    }

    fn evaluate(
        self,
        source: &str,
        rendered: &Rendered,
        ids: &[&str],
        timeout: Duration,
    ) -> Result<(Bodies, PreviewEngine), String> {
        let commands = translate::commands(source, &rendered.outline)?;
        match self {
            Self::Cli(cli) => {
                cli_meshes(commands, &cli, ids, timeout).map(|bodies| (bodies, PreviewEngine::Cli))
            }
            #[cfg(feature = "solidcraft")]
            Self::InProcess => native::evaluate(commands, ids, timeout, false)
                .map(|(bodies, engine, _)| (bodies, engine)),
        }
    }
}

pub(super) fn preview(source: &str, rendered: &mut Rendered) {
    let Some(engine) = Engine::active() else {
        return;
    };
    if rendered.bodies.is_empty()
        || !rendered.step_issues.is_empty()
        || !rendered.failed_bodies.is_empty()
    {
        return;
    }
    let ids: Vec<_> = rendered.bodies.iter().map(|(id, _)| id.as_str()).collect();
    let message = match engine
        .evaluate(source, rendered, &ids, Duration::from_secs(15))
        .and_then(|(bodies, engine)| combine(&bodies).map(|combined| (combined, bodies, engine)))
    {
        Ok((mesh, bodies, engine)) => {
            rendered.mesh = mesh;
            rendered.bodies = bodies;
            engine.preview_status().to_owned()
        }
        Err(error) => format!("SolidCraft preview unavailable; using OpenRSCAD: {error}"),
    };
    if !rendered.diagnostics.is_empty() {
        rendered.diagnostics.push('\n');
    }
    rendered.diagnostics.push_str(&message);
}

/// Draft publication uses only its result body. Leave native overlap and reference data intact.
pub(super) fn extrude_draft(
    source: &str,
    rendered: &mut Rendered,
    id: &str,
) -> Option<PreviewEngine> {
    let engine = Engine::active()?;
    if !rendered.step_issues.is_empty() || !rendered.failed_bodies.is_empty() {
        return None;
    }
    let index = rendered.bodies.iter().position(|(body, _)| body == id)?;
    let (mut bodies, engine) = engine
        .evaluate(source, rendered, &[id], Duration::from_millis(750))
        .ok()?;
    rendered.bodies[index] = bodies.pop()?;
    Some(engine)
}

type Bodies = Vec<(String, Mesh)>;
pub(super) type TriangleFaceNames = BTreeMap<String, Vec<String>>;

pub(super) struct DirectPreview {
    pub output: TrackedRender,
    pub face_names: TriangleFaceNames,
    pub identity: String,
    pub draft_engine: Option<PreviewEngine>,
}

pub(super) fn strict_requested() -> bool {
    std::env::var_os("SCADENCE_SOLIDCRAFT_STRICT").as_deref() == Some(OsStr::new("1"))
}

pub(super) fn preferred() -> bool {
    if strict_requested() {
        return true;
    }
    let native = std::env::var_os("SCADENCE_SOLIDCRAFT_NATIVE");
    cfg!(feature = "solidcraft")
        && native.as_deref() != Some(OsStr::new("0"))
        && (native.as_deref() == Some(OsStr::new("1"))
            || std::env::var_os("SCADENCE_SOLIDCRAFT_CLI").is_none())
}

pub(super) fn model_error(error: String) -> String {
    let mode = if strict_requested() { " strict" } else { "" };
    format!("SolidCraft{mode}: {error}")
}

/// A native failure must not change the document's engine.
pub(super) fn finished(
    source: &str,
    legacy: impl FnOnce() -> Result<Rendered, String>,
) -> Result<Rendered, String> {
    if preferred() {
        model_preview(source, false, None, false, evaluation_budget(false), false)
            .and_then(|preview| preview.output.result)
            .map_err(model_error)
    } else {
        legacy()
    }
}

pub(super) fn save_design(_source: &str, _path: &std::path::Path) -> Result<(), String> {
    #[cfg(feature = "solidcraft")]
    return direct::save_design(_source, _path).map_err(model_error);
    #[cfg(not(feature = "solidcraft"))]
    Err("SolidCraft design export requires the in-process SolidCraft build".into())
}

pub(super) fn evaluation_budget(draft: bool) -> Duration {
    Duration::from_secs(if draft { 2 } else { 45 })
}

pub(super) fn model_preview(
    _source: &str,
    _draft: bool,
    _overlap_body: Option<&str>,
    _sketch_only: bool,
    _timeout: Duration,
    _use_disk_cache: bool,
) -> Result<DirectPreview, String> {
    #[cfg(feature = "solidcraft")]
    return direct::model_preview(
        _source,
        _draft,
        _overlap_body,
        _sketch_only,
        _timeout,
        _use_disk_cache,
    );
    #[cfg(not(feature = "solidcraft"))]
    Err("strict mode requires the in-process SolidCraft build".into())
}

fn cli_meshes(
    mut commands: Vec<Value>,
    cli: &OsStr,
    ids: &[&str],
    timeout: Duration,
) -> Result<Bodies, String> {
    if commands.iter().any(|step| {
        matches!(
            step["command"].as_str(),
            Some("scadence.planar_rim" | "scadence.slot_rims" | "scadence.straight_seams")
        )
    }) {
        return Err("Rim and seam treatments require the in-process SolidCraft build".into());
    }
    let temp = tempfile::tempdir().map_err(|error| error.to_string())?;
    let script = temp.path().join("preview.json");
    let stl = |index| temp.path().join(format!("body-{index}.stl"));
    for (index, id) in ids.iter().enumerate() {
        commands.push(json!({"command":"file.export","params":{
            "path":stl(index),"bodies":[id],"format":"stl","flat_faces":"compact","visible_only":false
        }}));
    }
    fs::write(
        &script,
        serde_json::to_vec(&commands).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let log = temp.path().join("preview.log");
    let mut child = Command::new(cli)
        .arg("run")
        .arg(&script)
        .args(["--quiet", "--param-check", "strict"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&log).map_err(|error| error.to_string())?)
        .spawn()
        .map_err(|error| error.to_string())?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < timeout => {
                thread::sleep(Duration::from_millis(10));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result
                    .err()
                    .map_or_else(|| "the preview timed out".into(), |error| error.to_string()));
            }
        }
    };
    if !status.success() {
        let error = File::open(log)
            .ok()
            .and_then(|file| BufReader::new(file).lines().next()?.ok());
        return Err(error.unwrap_or_else(|| format!("the engine exited with {status}")));
    }
    let mut bodies = Vec::with_capacity(ids.len());
    for (index, &id) in ids.iter().enumerate() {
        // Reuse Scadence's existing mesh-import path. Files and commands stay in the scratch directory.
        let mesh = scadence_openscad::render_for_import(
            &format!("import(\"body-{index}.stl\");"),
            Some(&script),
            &[],
        )?
        .mesh;
        if mesh.is_empty() {
            return Err(format!("{id}: empty SolidCraft mesh"));
        }
        bodies.push((id.to_owned(), mesh));
    }
    Ok(bodies)
}

fn combine(bodies: &[(String, Mesh)]) -> Result<Mesh, String> {
    let mut combined = Mesh::default();
    for (id, mesh) in bodies {
        if combined.triangle_count() + mesh.triangle_count() > 1_000_000 {
            return Err(format!("{id}: preview triangle limit exceeded"));
        }
        let base = u32::try_from(combined.positions.len()).map_err(|error| error.to_string())?;
        combined
            .indices
            .extend(mesh.indices.iter().map(|index| base + index));
        combined.positions.extend_from_slice(&mesh.positions);
        combined.normals.extend_from_slice(&mesh.normals);
    }
    Ok(combined)
}
