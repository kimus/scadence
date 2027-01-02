//! A SolidCraft session confined to one background thread in the Scadence process.
use std::{
    sync::{Arc, OnceLock, mpsc},
    thread,
    time::{Duration, Instant},
};

use scadence_openscad::TreatmentView;
use scadence_viewport::Mesh;
use serde_json::{Value, json};
use solidcraft_engine::{
    Session,
    doc::{
        naming,
        progress::{self, Progress},
    },
    kernel::api::Mesh as CraftMesh,
};

use super::{Bodies, PreviewEngine, TriangleFaceNames};

pub(super) struct OverlapProbe {
    pub target: String,
    pub neighbors: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Evaluation {
    pub bodies: Bodies,
    #[serde(skip, default = "cached_engine")]
    pub engine: PreviewEngine,
    pub faces: TriangleFaceNames,
    #[serde(skip)]
    pub overlaps: Vec<String>,
    pub treatments: Vec<TreatmentView>,
}

fn cached_engine() -> PreviewEngine {
    PreviewEngine::Cached
}

type ResultMeshes = Result<Evaluation, String>;

struct Request {
    commands: Vec<Value>,
    ids: Vec<String>,
    label_faces: bool,
    probe: Option<OverlapProbe>,
    progress: Arc<Progress>,
    reply: mpsc::Sender<ResultMeshes>,
}

static WORKER: OnceLock<Result<mpsc::SyncSender<Request>, String>> = OnceLock::new();

pub(super) fn evaluate(
    commands: Vec<Value>,
    ids: &[&str],
    timeout: Duration,
    label_faces: bool,
) -> Result<(Bodies, PreviewEngine, TriangleFaceNames), String> {
    evaluate_probed(commands, ids, timeout, label_faces, None)
        .map(|result| (result.bodies, result.engine, result.faces))
}

pub(super) fn evaluate_probed(
    commands: Vec<Value>,
    ids: &[&str],
    timeout: Duration,
    label_faces: bool,
    probe: Option<OverlapProbe>,
) -> ResultMeshes {
    let worker = WORKER
        .get_or_init(|| {
            let (send, receive) = mpsc::sync_channel::<Request>(1);
            thread::Builder::new()
                .name("solidcraft-session".into())
                .spawn(move || {
                    let mut session = None;
                    while let Ok(request) = receive.recv() {
                        if request.progress.is_cancelled() {
                            continue;
                        }
                        let result = progress::watch(Arc::clone(&request.progress), || {
                            run(
                                &mut session,
                                request.commands,
                                &request.ids,
                                request.label_faces,
                                request.probe,
                            )
                        });
                        if request.progress.is_cancelled() {
                            session = None;
                        }
                        let _ = request.reply.send(result);
                    }
                })
                .map_err(|error| error.to_string())?;
            Ok(send)
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let (reply, result) = mpsc::channel();
    let progress = Arc::new(Progress::default());
    let started = Instant::now();
    let remaining = || timeout.saturating_sub(started.elapsed());
    let timeout_error = || {
        format!(
            "SolidCraft exceeded its {} ms evaluation budget",
            timeout.as_millis()
        )
    };
    let mut request = Request {
        commands,
        ids: ids.iter().map(|id| (*id).into()).collect(),
        label_faces,
        probe,
        progress: Arc::clone(&progress),
        reply,
    };
    loop {
        match worker.try_send(request) {
            Ok(()) => break,
            Err(mpsc::TrySendError::Full(pending)) => {
                let left = remaining();
                if left.is_zero() {
                    return Err(timeout_error());
                }
                request = pending;
                thread::sleep(left.min(Duration::from_millis(5)));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    match result.recv_timeout(remaining()) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            progress.cancel();
            Err(timeout_error())
        }
        Err(error) => Err(error.to_string()),
    }
}

struct Cached {
    session: Session,
    commands: Vec<Value>,
    empty: std::collections::BTreeSet<String>,
    treatments: Vec<TreatmentView>,
    captured_triangles: usize,
    edits: usize,
}

fn replay(cache: &mut Option<Cached>, commands: Vec<Value>) -> Result<(&mut Cached, bool), String> {
    let mut warm = false;
    if let Some(current) = cache {
        warm = current.commands == commands;
        // Bound the command session's own undo history. Undo in Scadence still edits its source.
        if !warm && current.edits < 32 {
            let update = if let Some(changes) = changed_parameters(&current.commands, &commands) {
                Some(("parameters.change", json!({"changes":changes})))
            } else {
                changed_extrusion(&current.commands, &commands).map(|(feature, distance)| {
                    (
                        "timeline.edit",
                        json!({"feature":feature,"set":{"extent":{"distance":distance}}}),
                    )
                })
            };
            if let Some((command, params)) = update
                && current.session.execute(command, &params).is_ok()
            {
                current.commands.clone_from(&commands);
                current.edits += 1;
                warm = true;
            }
        }
    }
    if !warm {
        // An exact command prefix has already been checked, including its treatment witnesses.
        let mut current = match cache.take() {
            Some(current) if current.edits < 32 && commands.starts_with(&current.commands) => {
                warm = true;
                current
            }
            _ => Cached {
                session: solidcraft_engine_app::session(),
                commands: Vec::new(),
                empty: std::collections::BTreeSet::new(),
                treatments: Vec::new(),
                captured_triangles: 0,
                edits: 0,
            },
        };
        let session = &mut current.session;
        let mut last_snapshot = None;
        for step in &commands[current.commands.len()..] {
            let cmd = step["command"]
                .as_str()
                .ok_or("Missing SolidCraft command")?;
            let capture = step["capture_treatment"]["body"]
                .as_str()
                .filter(|_| current.captured_triangles < 400_000);
            let before = capture.and_then(|id| snapshot(session, id, &mut last_snapshot));
            if cmd == "scadence.optional_boolean" {
                if let Some(id) = optional_boolean(session, &step["params"])? {
                    current.empty.insert(id);
                }
            } else if matches!(
                cmd,
                "scadence.planar_rim" | "scadence.slot_rims" | "scadence.straight_seams"
            ) {
                edge_treatment(session, &step["params"])?;
            } else {
                session
                    .execute(cmd, &step["params"])
                    .map_err(|error| error.to_string())?;
            }
            if let Some(id) = capture
                && let Some(before) = before
                && let Some(after) = snapshot(session, id, &mut last_snapshot)
            {
                current.captured_triangles += before.triangle_count() + after.triangle_count();
                if current.captured_triangles <= 400_000 {
                    let tag = &step["capture_treatment"];
                    current.treatments.push(TreatmentView {
                        body: tag["published_body"].as_str().unwrap_or(id).to_owned(),
                        binding: tag["binding"].as_str().unwrap_or_default().into(),
                        rim: tag["rim"].as_bool().unwrap_or_default(),
                        slot_drawing: tag["slot_drawing"].as_str().map(str::to_owned),
                        before,
                        after,
                    });
                }
            }
        }
        current.commands = commands;
        current.edits += usize::from(warm);
        *cache = Some(current);
    }
    Ok((cache.as_mut().ok_or("Missing SolidCraft session")?, warm))
}

fn run(
    cache: &mut Option<Cached>,
    commands: Vec<Value>,
    ids: &[String],
    label_faces: bool,
    probe: Option<OverlapProbe>,
) -> ResultMeshes {
    let (current, warm) = replay(cache, commands)?;
    let ids: Vec<_> = ids
        .iter()
        .filter(|id| !current.empty.contains(*id))
        .cloned()
        .collect();
    let (bodies, faces) = match meshes(&current.session, &ids, label_faces) {
        Ok(result) => result,
        Err(error) => {
            *cache = None;
            return Err(error);
        }
    };
    let overlaps = if let Some(mut probe) = probe {
        probe.neighbors.retain(|id| !current.empty.contains(id));
        if probe.neighbors.is_empty() {
            Vec::new()
        } else {
            interference(&mut current.session, probe)?
        }
    } else {
        Vec::new()
    };
    Ok(Evaluation {
        bodies,
        faces,
        overlaps,
        treatments: current.treatments.clone(),
        engine: PreviewEngine::InProcess { warm },
    })
}

pub(super) fn save_design(
    commands: Vec<Value>,
    bodies: &[(&str, bool)],
    path: &std::path::Path,
) -> Result<(), String> {
    let path = path
        .to_str()
        .ok_or("SolidCraft requires a UTF-8 output path")?;
    with_visible_design(commands, bodies, |session| {
        session
            .execute("file.save", &json!({"path":path,"cache":false}))
            .map(|_| ())
            .map_err(|error| error.to_string())
    })
}

pub(super) fn with_visible_design<T>(
    commands: Vec<Value>,
    bodies: &[(&str, bool)],
    use_session: impl FnOnce(&mut Session) -> Result<T, String>,
) -> Result<T, String> {
    let mut cache = None;
    let (current, _) = replay(&mut cache, commands)?;
    let session = &mut current.session;
    check_results(session)?;
    let state = session.world_state().map_err(|error| error.to_string())?;
    let mut visible = std::collections::BTreeSet::new();
    for &(id, hidden) in bodies {
        if current.empty.contains(id) {
            continue;
        }
        if state.body(id).is_none() {
            return Err(format!("SolidCraft did not produce {id}"));
        }
        if !hidden {
            visible.insert(id);
        }
    }
    // Keep tool bodies for the timeline but do not show them as finished parts.
    let hidden: Vec<_> = state
        .bodies
        .iter()
        .map(|body| body.name.as_str())
        .filter(|name| !visible.contains(name))
        .collect();
    if !hidden.is_empty() {
        session
            .execute(
                "browser.visibility",
                &json!({"items":hidden,"visible":false}),
            )
            .map_err(|error| error.to_string())?;
    }
    use_session(session)
}

fn viewport_mesh(mesh: &CraftMesh) -> Result<Mesh, String> {
    let vertices: Vec<_> = mesh.positions.iter().map(|p| [p.x, p.y, p.z]).collect();
    Mesh::from_triangles(&vertices, &mesh.triangles).map_err(|error| error.to_string())
}

fn snapshot(
    session: &Session,
    id: &str,
    previous: &mut Option<(Arc<CraftMesh>, Arc<Mesh>)>,
) -> Option<Arc<Mesh>> {
    let state = session.world_state().ok()?;
    let mesh = state.body(id)?.mesh();
    // The after-mesh of one treatment is often the before-mesh of the next.
    if let Some((source, viewport)) = previous
        && Arc::ptr_eq(source, &mesh)
    {
        return Some(Arc::clone(viewport));
    }
    let viewport = Arc::new(viewport_mesh(&mesh).ok()?);
    *previous = Some((mesh, Arc::clone(&viewport)));
    Some(viewport)
}

fn optional_boolean(session: &mut Session, params: &Value) -> Result<Option<String>, String> {
    let target = params["target"]
        .as_str()
        .ok_or("Missing optional Boolean body")?;
    if let Err(error) = session.execute("solid.combine", params) {
        // A kept offcut is optional. Only omit it when measured against its one cutter.
        if !params["tools"]
            .as_array()
            .is_some_and(|tools| tools.len() == 1)
        {
            return Err(error.to_string());
        }
        let reports = interference_report(session, target, &params["tools"])?;
        let volume = reports
            .iter()
            .try_fold(0., |sum, pair| {
                pair["volume_mm3"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 0.)
                    .map(|v| sum + v)
            })
            .ok_or("SolidCraft did not measure the optional Boolean overlap")?;
        let empty = match params["operation"].as_str() {
            Some("intersect") => volume == 0.,
            Some("cut") => session
                .world_state()
                .map_err(|error| error.to_string())?
                .body(target)
                .and_then(|body| body.volume())
                .is_some_and(|body| body > 0. && (volume - body).abs() <= 1e-8 * body),
            _ => false,
        };
        if !empty {
            return Err(error.to_string());
        }
        session
            .execute(
                "solid.remove",
                &json!({"bodies":[target],"name":params["name"]}),
            )
            .map_err(|error| error.to_string())?;
    }
    let has_body = session
        .world_state()
        .map_err(|error| error.to_string())?
        .body(target)
        .is_some();
    Ok((!has_body).then(|| target.to_owned()))
}

fn interference_report(
    session: &mut Session,
    target: &str,
    neighbors: &Value,
) -> Result<Vec<Value>, String> {
    let result = session
        .execute(
            "inspect.interference",
            &json!({"bodies":[target],"against":neighbors,"budget_s":0.4}),
        )
        .map_err(|error| error.to_string())?;
    if !result["unchecked"].as_array().is_some_and(Vec::is_empty) {
        return Err("SolidCraft could not classify every draft overlap".into());
    }
    result["interferences"]
        .as_array()
        .cloned()
        .ok_or_else(|| "Missing SolidCraft overlap results".into())
}

fn interference(session: &mut Session, probe: OverlapProbe) -> Result<Vec<String>, String> {
    interference_report(session, &probe.target, &json!(probe.neighbors))?
        .iter()
        .filter_map(|pair| {
            match pair["volume_mm3"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.)
            {
                Some(0.) => None,
                Some(_) => Some(Ok(pair)),
                None => Some(Err(
                    "SolidCraft did not measure the draft overlap".to_owned()
                )),
            }
        })
        .map(|pair| {
            let pair = pair?;
            let id = if pair["a"] == probe.target {
                &pair["b"]
            } else {
                &pair["a"]
            };
            id.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "SolidCraft overlap omitted a body name".to_owned())
        })
        .collect()
}

fn edge_treatment(session: &mut Session, params: &Value) -> Result<(), String> {
    use scadence_openscad::model::{BoxFace, PlanarRim, SlotRim, StraightSeam};
    let text = |key| {
        params[key]
            .as_str()
            .ok_or_else(|| format!("Missing rim {key}"))
    };
    let id = text("body")?;
    let state = session.world_state().map_err(|error| error.to_string())?;
    let mesh = state.body(id).ok_or("Missing rim target")?.mesh();
    let polylines: Vec<_> = mesh
        .edges
        .iter()
        .map(|line| line.iter().map(|p| [p.x, p.y, p.z]).collect())
        .collect();
    let mut ids = std::collections::BTreeSet::new();
    let mut edges = Vec::new();
    if let Some(seams) = params.get("seams") {
        let seams: Vec<StraightSeam> =
            serde_json::from_value(seams.clone()).map_err(|error| error.to_string())?;
        let vertices: Vec<_> = mesh.positions.iter().map(|p| [p.x, p.y, p.z]).collect();
        let viewport =
            Mesh::from_triangles(&vertices, &mesh.triangles).map_err(|error| error.to_string())?;
        for mut seam in seams {
            if !seam.resolve_on_mesh(&viewport) {
                return Err(format!(
                    "The exact SolidCraft edges do not match {}",
                    seam.reference.source()
                ));
            }
            let [a, b] = seam.ends;
            edges.push(json!(std::array::from_fn::<_, 3, _>(
                |i| (a[i] + b[i]) * 0.5
            )));
        }
    } else if let Some(profiles) = params.get("profiles") {
        let profiles: Vec<SlotRim> =
            serde_json::from_value(profiles.clone()).map_err(|error| error.to_string())?;
        for profile in profiles {
            ids.extend(profile.edge_indices(&polylines).ok_or_else(|| {
                format!(
                    "The exact SolidCraft edges do not match {}",
                    profile.reference.source()
                )
            })?);
        }
    } else {
        let face = BoxFace::from_name(text("face")?).ok_or("Unknown planar rim face")?;
        let reference = PlanarRim {
            face,
            inner: params["inner"].as_bool().unwrap_or_default(),
        };
        let vertices: Vec<_> = mesh.positions.iter().map(|p| [p.x, p.y, p.z]).collect();
        let viewport =
            Mesh::from_triangles(&vertices, &mesh.triangles).map_err(|error| error.to_string())?;
        ids.extend(
            reference
                .edge_indices(&viewport, &polylines)
                .ok_or("The exact SolidCraft edges do not match the saved planar rim")?,
        );
    }
    edges.extend(
        ids.into_iter()
            .map(|index| json!({"body":id,"index":index})),
    );
    let mut args = json!({"body":id,"edges":edges,"name":text("name")?,"tangent_chain":false});
    let (cmd, field) = match text("kind")? {
        "chamfer" => ("solid.chamfer", "distance"),
        "fillet" => ("solid.fillet", "radius"),
        _ => return Err("Unknown planar rim treatment".into()),
    };
    args[field] = params["amount"].clone();
    session
        .execute(cmd, &args)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn changed_parameters(old: &[Value], new: &[Value]) -> Option<serde_json::Map<String, Value>> {
    // shortcut: reuse only primitive timelines until topology-sensitive edits have parity coverage.
    if old.len() != new.len()
        || new.iter().any(|step| {
            !matches!(
                step["command"].as_str(),
                Some("parameters.add" | "solid.box" | "solid.cylinder")
            )
        })
    {
        return None;
    }
    let mut changes = serde_json::Map::new();
    for (before, after) in old.iter().zip(new).filter(|(a, b)| a != b) {
        if after["command"] != "parameters.add" {
            return None;
        }
        let name = after["params"]["name"].as_str()?;
        let expression = after["params"].get("expression")?;
        let mut expected = before.clone();
        expected["params"]["expression"] = expression.clone();
        if &expected != after {
            return None;
        }
        changes.insert(name.to_owned(), expression.clone());
    }
    (!changes.is_empty()).then_some(changes)
}

fn changed_extrusion<'a>(old: &[Value], new: &'a [Value]) -> Option<(&'a str, &'a Value)> {
    if old.len() != new.len()
        || new.iter().any(|step| {
            step["command"] == "scadence.optional_boolean"
                || step.get("capture_treatment").is_some()
        })
    {
        return None;
    }
    let mut differences = old.iter().zip(new).filter(|(a, b)| a != b);
    let (a, b) = differences.next()?;
    if differences.next().is_some()
        || a["command"] != "solid.extrude"
        || a["params"]["face"].is_null()
        || a["params"]["direction"] == "negative"
    {
        return None;
    }
    let mut expected = a.clone();
    let distance = b["params"].get("distance")?;
    expected["params"]["distance"] = distance.clone();
    let name = b["params"]["name"].as_str()?;
    (expected == *b && !name.is_empty()).then_some((name, distance))
}

fn check_results(session: &Session) -> Result<(), String> {
    if let Some((step, error)) = session
        .model
        .results
        .iter()
        .find_map(|step| step.error.as_ref().map(|error| (&step.name, error)))
    {
        return Err(format!("{step}: {error}"));
    }
    Ok(())
}

fn meshes(
    session: &Session,
    ids: &[String],
    label_faces: bool,
) -> Result<(Bodies, TriangleFaceNames), String> {
    check_results(session)?;
    let state = session.world_state().map_err(|error| error.to_string())?;
    let mut faces = TriangleFaceNames::new();
    let bodies = ids
        .iter()
        .map(|id| {
            let body = state
                .body(id)
                .ok_or_else(|| format!("SolidCraft did not produce {id}"))?;
            let mesh = body.mesh();
            let result = viewport_mesh(&mesh)?;
            if label_faces {
                if mesh.tri_face.len() != result.triangle_count() {
                    return Err(format!(
                        "{id}: cannot map SolidCraft faces to the viewport mesh"
                    ));
                }
                // Same names as model.faces, without calculating areas, centroids and surface details.
                let names = naming::face_names(body);
                let triangle_names = mesh
                    .tri_face
                    .iter()
                    .map(|index| {
                        names
                            .get(*index as usize)
                            .filter(|name| !name.is_empty())
                            .cloned()
                            .ok_or("SolidCraft face has no stable name".to_owned())
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                faces.insert(id.clone(), triangle_names);
            }
            Ok((id.clone(), result))
        })
        .collect::<Result<_, String>>()?;
    Ok((bodies, faces))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_mesh_names_match_solidcraft_face_inspection() {
        let source = include_str!("../../../../examples/chamfer-box.scadence");
        let commands = super::super::translate::commands(source, &[]).unwrap();
        let mut cache = None;
        let (current, _) = replay(&mut cache, commands).unwrap();
        let session = &mut current.session;
        let (_, labels) = meshes(session, &["block".into()], true).unwrap();
        let state = session.world_state().unwrap();
        let mesh = state.body("block").unwrap().mesh();
        let rows = session
            .execute("model.faces", &json!({"body":"block"}))
            .unwrap();
        let names: std::collections::BTreeMap<_, _> = rows["faces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|face| {
                (
                    face["index"].as_u64().unwrap(),
                    face["name"].as_str().unwrap(),
                )
            })
            .collect();
        let expected: Vec<_> = mesh
            .tri_face
            .iter()
            .map(|index| names[&u64::from(*index)])
            .collect();
        assert_eq!(labels["block"], expected);
    }
}
