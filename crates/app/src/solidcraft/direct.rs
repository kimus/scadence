//! Direct previews for models whose viewport data needs no legacy solid evaluation.
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use scadence_openscad::{
    Overlap, Rendered, StepIssue, TrackedRender,
    model::{self, Drawing, Geometry},
    source_scalar_evaluator, source_sketches,
};
use scadence_viewport::Mesh;

use super::{Bodies, DirectPreview, PreviewEngine, cache, combine, native, translate};

#[cfg(test)]
pub(super) fn preview(source: &str, draft_body: Option<&str>) -> Result<DirectPreview, String> {
    evaluate(
        source,
        draft_body.is_some(),
        draft_body,
        false,
        false,
        Duration::from_millis(750),
        false,
    )
}

pub(super) fn model_preview(
    source: &str,
    draft: bool,
    overlap_body: Option<&str>,
    sketch_only: bool,
    timeout: Duration,
    use_disk_cache: bool,
) -> Result<DirectPreview, String> {
    evaluate(
        source,
        draft,
        overlap_body,
        true,
        sketch_only,
        timeout,
        use_disk_cache,
    )
}

pub(super) fn save_design(source: &str, path: &std::path::Path) -> Result<(), String> {
    let model = model::read(source)?;
    if model
        .features
        .iter()
        .any(|feature| matches!(feature.geometry, Geometry::Imported(_)))
    {
        return Err("SolidCraft design export does not support embedded meshes".into());
    }
    let bodies: Vec<_> = model
        .bodies()
        .map(|feature| (feature.body.id.as_str(), feature.body.hidden))
        .collect();
    if bodies.is_empty() {
        return Err("The model has no solid features to export".into());
    }
    native::save_design(design_commands(source, &model)?, &bodies, path)
}

pub(crate) fn studio_candidates(
    source: &str,
) -> Result<solidcraft_engine::render::ProductScene, String> {
    let model = model::read(source)?;
    let bodies: Vec<_> = model
        .bodies()
        .filter(|feature| !matches!(feature.geometry, Geometry::Imported(_)))
        .map(|feature| (feature.body.id.as_str(), false))
        .collect();
    native::with_visible_design(design_commands(source, &model)?, &bodies, |session| {
        solidcraft_engine::product_scene::extract(session).map_err(|error| error.to_string())
    })
}

/// Recover only editable sketch diagnostics after a rejected desktop preview. No solid
/// is regenerated here; export and replay still receive the original failure.
pub(crate) fn repairable_preview(source: &str, error: &str) -> Option<Rendered> {
    let model = model::read(source).ok()?;
    let mut rendered = source_sketches(
        &model,
        source,
        source_scalar_evaluator(&model, source).ok()?,
    )
    .ok()?;
    for feature in &model.features {
        let Geometry::Extrude {
            sketch,
            face: Some((_, boundary)),
            ..
        } = &feature.geometry
        else {
            continue;
        };
        let Some(sketch) = model.sketch(sketch) else {
            continue;
        };
        if !rendered.step_issues.contains_key(&sketch.item.id)
            && let Err(message) =
                translate::profile::selected_regions(&rendered.outline, sketch, boundary)
        {
            rendered.step_issues.insert(
                feature.binding.clone(),
                StepIssue {
                    blocked: false,
                    message,
                },
            );
        }
    }
    if rendered.step_issues.is_empty() {
        return None;
    }
    rendered
        .failed_bodies
        .extend(model.bodies().map(|feature| feature.body.id.clone()));
    rendered.diagnostics = error.to_owned();
    Some(rendered)
}

fn design_commands(source: &str, model: &model::Model) -> Result<Vec<serde_json::Value>, String> {
    let rendered = source_sketches(model, source, source_scalar_evaluator(model, source)?)?;
    if let Some(issue) = rendered.step_issues.values().next() {
        return Err(issue.message.clone());
    }
    translate::commands_for_model(source, model, &rendered.outline, true)
}

fn evaluate(
    source: &str,
    draft: bool,
    overlap_body: Option<&str>,
    strict: bool,
    sketch_only: bool,
    timeout: Duration,
    use_disk_cache: bool,
) -> Result<DirectPreview, String> {
    let started = Instant::now();
    let model = model::read(source)?;
    if !strict
        && (!model
            .features
            .iter()
            .any(|f| matches!(f.geometry, Geometry::Extrude { .. }))
            || model.sketches.iter().any(|s| {
                !s.constraints.is_empty()
                    || !matches!(
                        s.drawings.as_slice(),
                        [Drawing::Rectangle { radius: None, .. }]
                    )
            }))
    {
        return Err("The direct preview needs plain literal XY rectangles".into());
    }
    let mut rendered = source_sketches(&model, source, source_scalar_evaluator(&model, source)?)?;
    if sketch_only || (strict && model.features.is_empty()) {
        return Ok(DirectPreview {
            output: TrackedRender {
                result: Ok(rendered),
                dependencies: BTreeSet::new(),
            },
            identity: String::new(),
            face_names: BTreeMap::new(),
            draft_engine: None,
        });
    }
    let mut embedded = Bodies::new();
    if strict {
        for feature in &model.features {
            if let Some(binding) = model::inputs(feature).find(|binding| {
                model
                    .by_binding(binding)
                    .is_some_and(|input| matches!(input.geometry, Geometry::Imported(_)))
            }) {
                return Err(format!(
                    "{}: SolidCraft cannot use embedded mesh {binding} as a feature input",
                    feature.binding
                ));
            }
        }
        for feature in model.bodies() {
            if let Geometry::Imported(mesh) = &feature.geometry {
                embedded.push((
                    feature.body.id.clone(),
                    mesh.viewport_mesh().map_err(|error| error.to_string())?,
                ));
            }
        }
    }
    if strict
        && !draft
        && model
            .features
            .iter()
            .all(|feature| matches!(feature.geometry, Geometry::Imported(_)))
    {
        rendered.mesh = combine(&embedded)?;
        rendered.bodies = embedded;
        rendered.diagnostics = "Embedded mesh · no geometry evaluator".into();
        return Ok(DirectPreview {
            output: TrackedRender {
                result: Ok(rendered),
                dependencies: BTreeSet::new(),
            },
            identity: String::new(),
            face_names: BTreeMap::new(),
            draft_engine: None,
        });
    }
    if !strict
        && !model.features.iter().all(|f| match f.geometry {
            Geometry::Box { .. } | Geometry::SolidExtrude { .. } => true,
            Geometry::Extrude { ref face, .. } => face.is_none(),
            _ => false,
        })
    {
        return Err(
            "The direct preview supports boxes and supported sketch or solid-face extrusions"
                .into(),
        );
    }
    if let Some(issue) = rendered.step_issues.values().next() {
        return Err(issue.message.clone());
    }
    let mut commands = translate::commands_for_model(source, &model, &rendered.outline, strict)?;
    if strict && !draft {
        let treatments: BTreeMap<_, _> = scadence_openscad::visible_treatments(&model)
            .into_iter()
            .map(|(body, binding)| (binding, body))
            .collect();
        for step in &mut commands {
            if let Some(replayed) = step
                .as_object_mut()
                .and_then(|step| step.remove("replayed_treatment"))
            {
                step["capture_treatment"] = replayed;
                continue;
            }
            let Some(name) = step["params"]["name"].as_str() else {
                continue;
            };
            let Some(body) = treatments.get(name) else {
                continue;
            };
            let Some(feature) = model.by_binding(name) else {
                continue;
            };
            step["capture_treatment"] = translate::treatment_capture(feature, body);
        }
    }
    let ids: Vec<_> = model
        .bodies()
        .filter(|f| !matches!(f.geometry, Geometry::Imported(_)))
        .map(|f| f.body.id.as_str())
        .collect();
    let probe = if strict {
        overlap_body.map(|target| native::OverlapProbe {
            target: target.to_owned(),
            neighbors: model
                .bodies()
                .filter(|feature| {
                    feature.body.id != target
                        && !feature.body.hidden
                        && !matches!(feature.geometry, Geometry::Imported(_))
                })
                .map(|feature| feature.body.id.clone())
                .collect(),
        })
    } else {
        None
    };
    let entry = if use_disk_cache && strict && !draft && probe.is_none() {
        cache::Entry::for_source(source)
    } else {
        None
    };
    let native::Evaluation {
        mut bodies,
        engine,
        faces: face_names,
        overlaps,
        treatments,
    } = match entry.as_ref().and_then(|entry| entry.load(&ids)) {
        Some(preview) => preview,
        None => {
            let preview = native::evaluate_probed(commands, &ids, timeout, !draft, probe)?;
            if let Some(entry) = entry {
                entry.store(&preview);
            }
            preview
        }
    };
    // shortcut: reject possible mesh overlap until the backend can classify it exactly.
    if let Some(target) = overlap_body
        && let Some((_, mesh)) = bodies.iter().find(|(id, _)| id == target)
        && let Some((id, _)) = embedded.iter().find(|(id, other)| {
            model
                .feature(id)
                .is_some_and(|feature| !feature.body.hidden)
                && !separated(bounds(mesh), bounds(other))
        })
    {
        return Err(format!(
            "SolidCraft cannot classify overlap with embedded mesh {id}"
        ));
    }
    // If a draft could touch another visible solid, let the existing overlap/Boolean path decide.
    if !strict && overlap_body.is_some_and(|id| !is_separate(&bodies, &model, id)) {
        return Err("Draft overlap needs the existing Boolean preview".into());
    }
    bodies.append(&mut embedded);
    let engine = match engine {
        PreviewEngine::Cached => PreviewEngine::Cached,
        _ => PreviewEngine::Direct {
            warm: matches!(engine, PreviewEngine::InProcess { warm: true }),
        },
    };
    let mesh = if !draft {
        combine(&bodies)?
    } else {
        Mesh::default()
    };
    let mut identity = String::new();
    if !draft {
        // Only carry an exact engine face reference across value changes, not across feature edits.
        identity = source.to_owned();
        let spans: Vec<_> = model.scalar_bindings().map(|(_, span)| span).collect();
        for span in spans.into_iter().rev() {
            identity.replace_range(span, "0");
        }
    }
    rendered.overlaps = model
        .bodies()
        .filter(|feature| overlaps.contains(&feature.body.id))
        .map(|feature| Overlap {
            id: feature.body.id.clone(),
            binding: feature.binding.clone(),
            name: feature.body.name.clone(),
        })
        .collect();
    if strict && !draft {
        for (id, mesh) in &bodies {
            let Some(feature) = model.feature(id) else {
                continue;
            };
            let walls =
                scadence_openscad::source_sketch_walls(&model, source, feature, &rendered.outline)
                    .unwrap_or_default();
            if !walls.is_empty() {
                rendered.sketch_walls.insert(id.clone(), walls);
            }
            let mut seams = scadence_openscad::source_straight_seams(
                &model,
                source,
                feature,
                &rendered.outline,
            )
            .unwrap_or_default();
            seams.retain_mut(|seam| seam.resolve_on_mesh(mesh));
            if !seams.is_empty() {
                rendered.straight_seams.insert(id.clone(), seams);
            }
            let (slots, handles) = if matches!(
                feature.geometry,
                Geometry::MoveFace {
                    box_backed: false,
                    ..
                }
            ) {
                let (replay_source, output) =
                    scadence_openscad::source_move_replay(&model, source, feature)?;
                let replay = model::read(&replay_source)?;
                let evaluate = source_scalar_evaluator(&replay, &replay_source)?;
                let outlines = source_sketches(&replay, &replay_source, evaluate)?.outline;
                let output = replay
                    .by_binding(&output)
                    .ok_or("Missing Move Face replay output")?;
                (
                    scadence_openscad::source_slot_rims(
                        &replay,
                        &replay_source,
                        output,
                        &outlines,
                    )?,
                    scadence_openscad::source_move_slots(
                        &replay,
                        &replay_source,
                        output,
                        &outlines,
                    )?,
                )
            } else {
                (
                    scadence_openscad::source_slot_rims(&model, source, feature, &rendered.outline)
                        .unwrap_or_default(),
                    scadence_openscad::source_move_slots(
                        &model,
                        source,
                        feature,
                        &rendered.outline,
                    )
                    .unwrap_or_default(),
                )
            };
            if !slots.is_empty() {
                rendered.slot_rims.insert(id.clone(), slots);
            }
            if !handles.is_empty() {
                rendered.move_slots.insert(id.clone(), handles);
            }
        }
    }
    rendered.mesh = mesh;
    rendered.bodies = bodies;
    rendered.treatment_views = treatments;
    rendered.diagnostics = format!(
        "{} ({:.1} ms)",
        engine.preview_status(),
        started.elapsed().as_secs_f64() * 1000.
    );
    Ok(DirectPreview {
        output: TrackedRender {
            result: Ok(rendered),
            dependencies: BTreeSet::new(),
        },
        identity,
        face_names,
        draft_engine: draft.then_some(engine),
    })
}

fn bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    mesh.positions.iter().fold(
        ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]),
        |(lo, hi), p| {
            (
                std::array::from_fn(|i| lo[i].min(p[i])),
                std::array::from_fn(|i| hi[i].max(p[i])),
            )
        },
    )
}

fn is_separate(bodies: &Bodies, model: &model::Model, target: &str) -> bool {
    let Some((_, mesh)) = bodies.iter().find(|(id, _)| id == target) else {
        return false;
    };
    let (lo, hi) = bounds(mesh);
    bodies
        .iter()
        .filter(|(id, _)| {
            id != target
                && model
                    .feature(id)
                    .is_some_and(|feature| !feature.body.hidden)
        })
        .all(|(_, mesh)| separated((lo, hi), bounds(mesh)))
}

fn separated((lo, hi): ([f32; 3], [f32; 3]), (other_lo, other_hi): ([f32; 3], [f32; 3])) -> bool {
    (0..3).any(|i| hi[i] < other_lo[i] || other_hi[i] < lo[i])
}

#[cfg(test)]
mod tests {
    const STUDIO_FIXTURE: &str = include_str!("../../tests/fixtures/solidcraft/studio.scadence");

    fn studio_scene() -> Result<solidcraft_engine::render::ProductScene, String> {
        let model = super::model::read(STUDIO_FIXTURE)?;
        crate::studio_backend::Visibility::from_model(&model)
            .scene(&super::studio_candidates(STUDIO_FIXTURE)?)
    }

    #[test]
    fn studio_scene_preserves_smooth_normals_and_visible_bodies() {
        let scene = studio_scene().unwrap();
        let mut names: Vec<_> = scene.meshes.iter().map(|body| body.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["backdrop", "print"]);
        assert!(scene.bounds.max.x < 99., "hidden body changed the framing");
        let print = scene
            .meshes
            .iter()
            .find(|body| body.name == "print")
            .unwrap();
        let mesh = &print.mesh;
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        assert!(mesh.triangles.iter().any(|ids| {
            let [a, b, c] = ids.map(|id| mesh.normals[id as usize]);
            // Radial normals that vary within a wall triangle allow smooth shading.
            [a, b, c].iter().all(|n| n.z.abs() < 1e-6)
                && (a.x - b.x).abs() + (a.y - b.y).abs() + (a.x - c.x).abs() + (a.y - c.y).abs()
                    > 0.01
        }));
    }

    #[test]
    #[ignore = "writes the native scene for the standalone Studio renderer probe"]
    fn capture_studio_probe_scene() {
        let Some(path) = std::env::var_os("SCADENCE_STUDIO_PROBE_SCENE") else {
            return;
        };
        let scene = studio_scene().unwrap();
        let meshes: Vec<_> = scene
            .meshes
            .iter()
            .map(|body| (body.name.as_str(), body.mesh.as_ref()))
            .collect();
        let file = std::fs::File::create_new(path).unwrap();
        serde_json::to_writer(file, &meshes).unwrap();
    }

    #[test]
    fn matching_duplicate_dimensions_keep_the_parameter_as_driver() {
        let source = include_str!("../../../../examples/constrained-bracket.scadence").replacen(
            "constraints: {",
            "constraints: {\n    checkWidth: length({refs:[\"bottom\"],value:60}),",
            1,
        );
        let model = super::model::read(&source).unwrap();
        let commands = super::design_commands(&source, &model).unwrap();
        assert!(
            commands
                .iter()
                .any(|command| command["params"]["value"] == "width")
        );
        assert!(
            commands
                .iter()
                .any(|command| command["params"]["driven"] == true)
        );
        assert!(strict_preview(&source, false, None, false).is_ok());
        let conflict = source.replace("value:60", "value:61");
        assert!(strict_preview(&conflict, false, None, false).is_err());
    }

    fn strict_preview(
        source: &str,
        draft: bool,
        overlap_body: Option<&str>,
        sketch_only: bool,
    ) -> Result<DirectPreview, String> {
        model_preview(
            source,
            draft,
            overlap_body,
            sketch_only,
            super::super::evaluation_budget(draft),
            false,
        )
    }

    use super::*;

    static SESSION: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_corpus_matches_native_geometry() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let pegboard = include_str!("../../../../examples/pegboard-finished.scadence")
            .split_once("const body_5 = chamfer")
            .unwrap()
            .0;
        let moved = format!(
            "{}\nconst widened = moveFace(finished, {{ faces: [\"right\", {{ slot: \"opening\", side: \"end\" }}], distance: 2 }});\nconst taller = moveFace(widened, {{ faces: [\"top\"], distance: 2 }});\n",
            include_str!("../../../../examples/move-face-block.scadence")
        );
        let source = [
            ("moved finished block", moved.as_str()),
            (
                "visual plate",
                include_str!("../../../../examples/visual-plate.scadence"),
            ),
            (
                "fillet",
                include_str!("../../../../examples/fillet-box.scadence"),
            ),
            (
                "chamfer",
                include_str!("../../../../examples/chamfer-box.scadence"),
            ),
            (
                "plate and fixture",
                include_str!("../../../../examples/plate-and-fixture.scadence"),
            ),
            (
                "constrained bracket",
                include_str!("../../../../examples/constrained-bracket.scadence"),
            ),
            (
                "subtract and offcut",
                include_str!("../../../../examples/subtract-pocket.scadence"),
            ),
            (
                "intersect and remainder",
                include_str!("../../../../examples/intersect-overlap.scadence"),
            ),
            (
                "split",
                include_str!("../../../../examples/split-plate.scadence"),
            ),
            (
                "finished slotted block",
                include_str!("../../../../examples/move-face-block.scadence"),
            ),
            (
                "attached extrusion",
                r#"// scadence-model:1
const blank = box({ size:[20,20,10] });
const profile = sketch({ plane: blank.face("top"), drawings:[rectangle({ at:[0,0], size:[3,2] })] });
const boss = extrude(profile, { distance: 4 });
"#,
            ),
            (
                "multiple moved faces",
                r#"// scadence-model:1
const blank = box({ size:[20,20,10] });
const moved = moveFace(blank, { faces:["right","top"], distance: 2 });
"#,
            ),
            (
                "inward face extrude",
                r#"// scadence-model:1
const blank = box({ size:[20,20,10] });
const shrunk = extrude(blank.face("top"), { distance: -2 });
"#,
            ),
            (
                "parametric SKÅDIS",
                include_str!("../../../../examples/skadis-pegboard.scadence"),
            ),
            ("pegboard with outer rim", pegboard),
            (
                "finished pegboard",
                include_str!("../../../../examples/pegboard-finished.scadence"),
            ),
        ];
        let mut errors = Vec::new();
        for (name, source) in source {
            match strict_preview(source, false, None, false) {
                Ok(preview) => {
                    let candidate = preview.output.result.unwrap();
                    if matches!(
                        name,
                        "fillet"
                            | "chamfer"
                            | "finished slotted block"
                            | "finished pegboard"
                            | "moved finished block"
                    ) && !candidate
                        .treatment_views
                        .iter()
                        .any(|view| view.before != view.after)
                    {
                        errors.push(format!("{name}: no pickable finishing history"));
                    }
                    if name == "moved finished block" && !candidate.move_slots.contains_key("blank")
                    {
                        errors.push(format!("{name}: moved slot is not pickable"));
                    }
                    let baseline = scadence_openscad::render_model(source, None)
                        .result
                        .unwrap();
                    if candidate.bodies.len() != baseline.bodies.len() {
                        errors.push(format!(
                            "{name}: expected {} bodies, got {}",
                            baseline.bodies.len(),
                            candidate.bodies.len()
                        ));
                        continue;
                    }
                    for (id, expected) in &baseline.bodies {
                        let actual = &candidate
                            .bodies
                            .iter()
                            .find(|(body, _)| body == id)
                            .unwrap()
                            .1;
                        let (lo, hi) = bounds(expected);
                        let (actual_lo, actual_hi) = bounds(actual);
                        let delta = lo
                            .into_iter()
                            .chain(hi)
                            .zip(actual_lo.into_iter().chain(actual_hi))
                            .map(|(a, b)| (a - b).abs())
                            .fold(0., f32::max);
                        let (expected, actual) = (volume(expected), volume(actual));
                        if delta > 0.05 || (actual - expected).abs() > 0.005 * expected {
                            errors.push(format!("{name}/{id}: bounds delta {delta:.4} mm, volume {actual:.3} vs {expected:.3} mm³"));
                        }
                    }
                }
                Err(error) => errors.push(format!("{name}: {error}")),
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_cut_keeps_the_untouched_face_name() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = include_str!("../../../../examples/subtract-pocket.scadence");
        let before = source.split_once("const { result:").unwrap().0;
        let before = strict_preview(before, false, None, false).unwrap();
        let after = strict_preview(source, false, None, false).unwrap();
        let left_face_names = |preview: DirectPreview| -> BTreeSet<String> {
            let rendered = preview.output.result.unwrap();
            let mesh = &rendered
                .bodies
                .iter()
                .find(|(id, _)| id == "body_1")
                .unwrap()
                .1;
            let xmin = bounds(mesh).0[0];
            mesh.indices
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
                .filter(|(_, tri)| {
                    tri.iter()
                        .all(|index| (mesh.positions[*index as usize][0] - xmin).abs() < 1e-5)
                })
                .map(|(index, _)| preview.face_names["body_1"][index].clone())
                .collect()
        };
        let untouched = left_face_names(before);
        assert_eq!(untouched.len(), 1);
        assert_eq!(left_face_names(after), untouched);
    }

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_probe_reports_positive_volume_only() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = r#"// scadence-model:1
const body_1 = box({ size: [10,10,10] });
const touch = box({ at: [10,0,0], size: [5,5,5] });
const cross = box({ at: [9,0,0], size: [5,5,5] });
const hidden = box({ at: [1,1,1], size: [5,5,5] });
view({ items: { hidden: { visible: false } } });
"#;
        let result = strict_preview(source, true, Some("body_1"), false)
            .unwrap()
            .output
            .result
            .unwrap();
        assert_eq!(
            result
                .overlaps
                .iter()
                .map(|overlap| overlap.id.as_str())
                .collect::<Vec<_>>(),
            ["cross"]
        );
    }

    #[test]
    #[ignore = "requires an idle SolidCraft worker"]
    fn parameter_batch_matches_cold_primitive_evaluation() {
        use std::fmt::Write as _;
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let mut source =
            "// scadence-model:1\nconst width = parameter(10);\nconst height = parameter(4);\n"
                .to_owned();
        for i in 0..36 {
            writeln!(
                source,
                "const block_{i} = box({{ at:[{},0,0], size:[width,8,height] }});",
                i * 20
            )
            .unwrap();
        }
        for width in 12..=14 {
            let edited = source
                .replace("parameter(10)", &format!("parameter({width})"))
                .replace("parameter(4)", "parameter(6)");
            let original = strict_preview(&source, false, None, false).unwrap();
            let start = Instant::now();
            let hot = strict_preview(&edited, false, None, false).unwrap();
            let hot_ms = start.elapsed().as_secs_f64() * 1000.;
            let start = Instant::now();
            let restored = strict_preview(&source, false, None, false).unwrap();
            let restored_ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(
                restored.output.result.unwrap().bodies,
                original.output.result.unwrap().bodies
            );
            strict_preview(
                "// scadence-model:1\nconst other = box({ size:[5,5,5] });\n",
                false,
                None,
                false,
            )
            .unwrap();
            let start = Instant::now();
            let cold = strict_preview(&edited, false, None, false).unwrap();
            let cold_ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(hot.face_names, cold.face_names);
            let hot = hot.output.result.unwrap();
            let cold = cold.output.result.unwrap();
            assert!(
                hot.diagnostics.contains("warm session"),
                "{}",
                hot.diagnostics
            );
            assert!(!cold.diagnostics.contains("warm session"));
            assert_eq!(hot.bodies, cold.bodies);
            println!(
                "36 primitive boxes: new values {hot_ms:.1} ms; cold replay {cold_ms:.1} ms; restore {restored_ms:.1} ms"
            );
        }
        let moved = source.replacen("at:[0,0,0]", "at:[1,0,0]", 1);
        assert!(
            !strict_preview(&moved, false, None, false)
                .unwrap()
                .output
                .result
                .unwrap()
                .diagnostics
                .contains("warm session")
        );
    }

    #[test]
    #[ignore = "requires an idle SolidCraft worker"]
    fn appended_pegboard_chamfer_reuses_the_validated_prefix() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = include_str!("../../../../examples/pegboard-finished.scadence");
        let (prefix, _) = source.split_once("const body_5 =").unwrap();
        let render = |source| {
            strict_preview(source, false, None, false)
                .unwrap()
                .output
                .result
                .unwrap()
        };

        for _ in 0..3 {
            let prefix = render(prefix);
            assert!(!prefix.treatment_views.is_empty());
            let start = Instant::now();
            let warm = render(source);
            let warm_ms = start.elapsed().as_secs_f64() * 1000.;
            assert!(
                warm.diagnostics.contains("warm session"),
                "{}",
                warm.diagnostics
            );

            render("// scadence-model:1\nconst other = box({ size:[5,5,5] });\n");
            let start = Instant::now();
            let cold = render(source);
            let cold_ms = start.elapsed().as_secs_f64() * 1000.;
            assert!(!cold.diagnostics.contains("warm session"));
            assert_eq!(warm.bodies, cold.bodies);
            assert_eq!(warm.treatment_views.len(), cold.treatment_views.len());
            assert!(
                cold.treatment_views
                    .windows(2)
                    .any(|pair| { std::sync::Arc::ptr_eq(&pair[0].after, &pair[1].before) })
            );
            for (a, b) in warm.treatment_views.iter().zip(&cold.treatment_views) {
                assert_eq!(a.binding, b.binding);
                assert_eq!(a.before, b.before);
                assert_eq!(a.after, b.after);
            }
            println!("Finished pegboard: append {warm_ms:.1} ms; cold {cold_ms:.1} ms");
        }
    }

    #[test]
    #[ignore = "requires an idle SolidCraft worker"]
    fn timed_out_pegboard_does_not_block_the_next_preview() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let box_source = "// scadence-model:1\nconst body = box({ size:[4,4,4] });\n";
        strict_preview(box_source, false, None, false).unwrap();
        let pegboard = include_str!("../../../../examples/pegboard-finished.scadence");
        let expired = model_preview(
            pegboard,
            false,
            None,
            false,
            Duration::from_millis(80),
            false,
        );
        assert!(expired.err().unwrap().contains("evaluation budget"));

        let result = model_preview(
            box_source,
            false,
            None,
            false,
            Duration::from_secs(3),
            false,
        )
        .unwrap()
        .output
        .result
        .unwrap();
        assert_eq!(result.bodies.len(), 1);
    }

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_wall_moves_keep_the_vertical_sketch_reference() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = r#"// scadence-model:1
const length = 20;
const outline = sketch({ plane: plane({ origin: [0,0,0], directions: XZ_DIRECTIONS }), drawings: {
    base: line({ from: [0,0], to: [length,0] }),
    diagonal: line({ from: [length,0], to: [0,length] }),
    side: line({ from: [0,length], to: [0,0] })
} });
"#;
        let draw = strict_preview(source, false, None, true)
            .unwrap()
            .output
            .result
            .unwrap();
        let topo = draw.outline[0].topology.as_ref().unwrap();
        let selected = topo
            .boundary(&[topo.face_at([4., 4.]).unwrap()].into())
            .unwrap();
        let profile = model::face::selection_source("outline", &selected);
        let code = format!("{source}const prism = extrude({profile}, {{ distance: 6 }});\n");
        let prism = strict_preview(&code, false, None, false)
            .unwrap()
            .output
            .result
            .unwrap();
        let reference = &prism.sketch_walls["prism"]
            .iter()
            .find(|wall| wall.reference[0] == "diagonal.line")
            .unwrap()
            .reference;
        let edited = format!("{code}const pulled = extrude(prism.wall({reference:?}), {{ distance: 4 }});\nconst pushed = extrude(pulled.wall({reference:?}), {{ distance: -2 }});\n")
            .replace("length = 20", "length = 24")
            .replace("side: line", "spare: rectangle({ at:[36,36], size:[4,4] }),\n    side: line");
        let preview = strict_preview(&edited, false, None, false)
            .unwrap()
            .output
            .result
            .unwrap();
        let (lo, hi) = bounds(&preview.bodies[0].1);
        assert!((hi[0] - (24. + 2. * std::f32::consts::SQRT_2)).abs() < 1e-4);
        assert_eq!((lo[1], hi[1]), (-6., 0.));
        assert!(
            preview.sketch_walls["prism"]
                .iter()
                .any(|wall| wall.reference == *reference)
        );
        let stale = edited.replace("diagonal: line", "replacement: line");
        assert!(
            strict_preview(&stale, false, None, false)
                .err()
                .unwrap()
                .contains("reselect face")
        );
        let restored = strict_preview(&edited, false, None, false)
            .unwrap()
            .output
            .result
            .unwrap();
        assert_eq!(bounds(&restored.bodies[0].1), (lo, hi));
    }

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_mixed_mesh_keeps_geometry_and_refuses_unclassified_overlap() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = "// scadence-model:1\nconst imported = importedMesh({ vertices: [[0,0,0],[1,0,0],[0,1,0],[0,0,1]], faces: [[0,2,1],[0,1,3],[0,3,2],[1,2,3]] });\nconst block = box({ at:[4,0,0], size:[2,2,2] });\n";
        let preview = strict_preview(source, false, None, false)
            .unwrap()
            .output
            .result
            .unwrap();
        let imported = &preview
            .bodies
            .iter()
            .find(|(id, _)| id == "imported")
            .unwrap()
            .1;
        assert_eq!(imported.triangle_count(), 4);
        assert_eq!(bounds(imported), ([0.; 3], [1.; 3]));
        assert_eq!(preview.bodies.len(), 2);
        assert!(strict_preview(source, true, Some("block"), false).is_ok());
        let overlapping = source.replace("at:[4,0,0]", "at:[0,0,0]");
        assert!(
            strict_preview(&overlapping, true, Some("block"), false)
                .err()
                .unwrap()
                .contains("overlap with embedded mesh imported")
        );
        let hidden = format!("{overlapping}view({{items:{{imported:{{visible:false}}}}}});");
        assert!(strict_preview(&hidden, true, Some("block"), false).is_ok());
    }

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_replay_renders_each_authored_state() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = include_str!("../../../../examples/constrained-bracket.scadence");
        let mut replay =
            scadence_openscad::replay::Replay::new_from_source(source.into(), None).unwrap();
        let mut states = Vec::new();
        while let Some(state) = replay.advance_with(|source, _, step| {
            let source = step.map_or(source, |step| &source[..step.declaration.end]);
            strict_preview(source, false, None, false)?.output.result
        }) {
            states.push(state.unwrap());
        }
        assert_eq!(states.len(), replay.steps().len());
        assert!(states.first().unwrap().mesh.is_empty());
        assert!(!states.last().unwrap().mesh.is_empty());
    }

    #[test]
    #[ignore = "requires the in-process SolidCraft build"]
    fn strict_boolean_omits_empty_offcuts_but_not_failed_targets() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let model = |op, cutter| {
            format!(
                "// scadence-model:1\nconst body_1 = box({{ size:[4,4,4] }});\nconst cutter = box({{ at:[{cutter},-1,-1], size:[8,8,8] }});\nconst {{ result: result, removed: offcut }} = {op}(body_1,cutter,{{keepRemoved:true}});\n"
            )
        };
        for (op, cutter) in [("subtract", 10), ("intersect", -1)] {
            let rendered = strict_preview(&model(op, cutter), false, None, false)
                .unwrap()
                .output
                .result
                .unwrap();
            assert_eq!(
                rendered
                    .bodies
                    .iter()
                    .map(|(id, _)| id.as_str())
                    .collect::<BTreeSet<_>>(),
                ["body_1", "cutter"].into()
            );
            let target = &rendered
                .bodies
                .iter()
                .find(|(id, _)| id == "body_1")
                .unwrap()
                .1;
            assert!((volume(target) - 64.).abs() < 1e-4);
        }
        assert!(strict_preview(&model("intersect", 10), false, None, false).is_err());
    }

    fn volume(mesh: &Mesh) -> f64 {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|tri| {
                let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] =
                    tri.map(|i| mesh.positions[i as usize].map(f64::from));
                ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx)
            })
            .sum::<f64>()
            .abs()
            / 6.
    }

    #[test]
    #[ignore = "manual benchmark for the in-process SolidCraft build"]
    fn direct_plate_draft_matches_double_evaluation() {
        let _session = SESSION.lock().unwrap_or_else(|error| error.into_inner());
        let source = include_str!("../../../../examples/plate-and-fixture.scadence");
        let draft = |distance| {
            source.replace("view({", &format!("const pull = extrude(body_1.face(\"top\"), {{ distance: {distance} }});\nview({{"))
        };
        let target = "body_1";
        let top =
            |bodies: &Bodies| bounds(&bodies.iter().find(|(id, _)| id == target).unwrap().1).1[2];
        let mut direct = Vec::new();
        let mut double = Vec::new();
        // Reverse the order in the second pair. Use distinct dimensions so neither path gets
        // to reuse the other path's tessellation for the same shape.
        for (only, variant) in [(true, 1), (false, 2), (false, 3), (true, 4)] {
            let offset = f64::from(variant) / 10.;
            preview(&draft(1. + offset), Some(target)).unwrap();
            for update in 2..12 {
                let distance = f64::from(update) + offset;
                let source = draft(distance);
                let start = Instant::now();
                let height = if only {
                    let result = preview(&source, Some(target)).unwrap();
                    direct.push(start.elapsed());
                    assert!(matches!(
                        result.draft_engine,
                        Some(PreviewEngine::Direct { warm: true })
                    ));
                    top(&result.output.result.unwrap().bodies)
                } else {
                    let baseline = scadence_openscad::render_model_draft(&source, None, None)
                        .result
                        .unwrap();
                    let commands = translate::commands(&source, &baseline.outline).unwrap();
                    let (bodies, engine, _) =
                        native::evaluate(commands, &[target], Duration::from_secs(3), false)
                            .unwrap();
                    double.push(start.elapsed());
                    assert!(matches!(engine, PreviewEngine::InProcess { warm: true }));
                    assert!((top(&bodies) - top(&baseline.bodies)).abs() < 1e-4);
                    top(&bodies)
                };
                assert!((height - (10. + distance) as f32).abs() < 1e-4);
            }
        }
        let median_ms = |mut samples: Vec<Duration>| {
            samples.sort_unstable();
            let middle = samples.len() / 2;
            (samples[middle - 1].as_secs_f64() + samples[middle].as_secs_f64()) * 500.
        };
        let overlapping = draft(4.).replace("at: [68, 0, 0]", "at: [58, 0, 0]");
        assert!(
            preview(&overlapping, Some(target))
                .err()
                .is_some_and(|error| error.contains("overlap"))
        );
        println!(
            "Plate draft median (20 distinct warm updates per path, evaluation only): SolidCraft only {:.1} ms; OpenRSCAD + SolidCraft {:.1} ms",
            median_ms(direct),
            median_ms(double)
        );
    }
}
