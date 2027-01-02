#![forbid(unsafe_code)]

pub mod model;
pub mod replay;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use openrscad_eval::{FileResolver, LoadedFile, NullResolver};
use openrscad_geom::{GeomCache, ManifoldKernel};
pub use openrscad_syntax::customizer::{Control, Param, ParamValue};
use openrscad_syntax::{Expr, Stmt};
use scadence_viewport::Mesh;

const EVALUATION_BUDGET: u64 = 10_000_000;

#[derive(Debug, Default)]
pub struct Rendered {
    pub mesh: Mesh,
    pub diagnostics: String,
    pub outline: Vec<SketchOutline>,
    pub step_issues: BTreeMap<String, StepIssue>,
    pub failed_bodies: BTreeSet<String>,
    pub bodies: Vec<(String, Mesh)>,
    pub overlaps: Vec<Overlap>,
    pub sketch_walls: BTreeMap<String, Vec<model::SketchWall>>,
    pub slot_rims: BTreeMap<String, Vec<model::SlotRim>>,
    pub move_slots: BTreeMap<String, Vec<model::MoveSlot>>,
    pub straight_seams: BTreeMap<String, Vec<model::StraightSeam>>,
    pub treatment_views: Vec<TreatmentView>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TreatmentView {
    pub body: String,
    pub binding: String,
    pub rim: bool,
    pub slot_drawing: Option<String>,
    pub before: Arc<Mesh>,
    pub after: Arc<Mesh>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub id: String,
    pub binding: String,
    pub name: String,
}

/// Renders a saved SCAD file in-process; callers should run this off the UI thread.
pub fn render_file(path: &Path) -> Result<Rendered, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    render_buffer(&source, Some(&path))
}

/// Renders the provided text, resolving includes and imports relative to its file, if any.
pub fn render_buffer(source: &str, path: Option<&Path>) -> Result<Rendered, String> {
    render_with_parameters(source, path, &[])
}

pub fn parameters(source: &str) -> Option<Vec<Param>> {
    let program = openrscad_syntax::parse(source).ok()?;
    Some(
        openrscad_syntax::customizer::extract(source)
            .params
            .into_iter()
            .filter(|param| {
                program.iter().any(
                    |stmt| matches!(&stmt.node, Stmt::Assign { name, .. } if name == &param.name),
                )
            })
            .collect(),
    )
}

pub fn render_with_parameters(
    source: &str,
    path: Option<&Path>,
    overrides: &[(String, ParamValue)],
) -> Result<Rendered, String> {
    render_tracked(source, path, overrides).result
}

/// Resolve an OpenSCAD snapshot for conversion, rejecting failed include/import lookups
/// even when the preview evaluator can otherwise return some geometry.
pub fn render_for_import(
    source: &str,
    path: Option<&Path>,
    overrides: &[(String, ParamValue)],
) -> Result<Rendered, String> {
    let files = DiskFiles {
        pathless: path.is_none(),
        ..Default::default()
    };
    let result = if path.is_some() {
        with_resolver(path, &files, |resolver, directory| {
            render(source, resolver, directory, overrides)
        })
    } else {
        render(source, &files, "", overrides)
    };
    if let Some(missing) = files.unavailable.into_inner().into_iter().next() {
        return Err(if path.is_none() {
            format!(
                "Cannot resolve OpenSCAD dependency {} without an input document path",
                missing.display()
            )
        } else {
            format!("Cannot read OpenSCAD dependency {}", missing.display())
        });
    }
    result
}

pub struct TrackedRender {
    pub result: Result<Rendered, String>,
    pub dependencies: BTreeSet<PathBuf>,
}

/// Record resolver lookups even when evaluation fails or a referenced file is missing.
pub fn render_tracked(
    source: &str,
    path: Option<&Path>,
    overrides: &[(String, ParamValue)],
) -> TrackedRender {
    tracked(path, |resolver, directory| {
        render(source, resolver, directory, overrides)
    })
}

pub fn render_model(source: &str, path: Option<&Path>) -> TrackedRender {
    render_model_draft(source, path, None)
}

/// Optionally probe positive-volume overlap for a current draft body, by stable item id.
pub fn render_model_draft(source: &str, path: Option<&Path>, probe: Option<&str>) -> TrackedRender {
    render_model_impl(source, path, probe, false)
}

/// Evaluate sketch outlines and pick topology without building downstream solids.
pub fn render_model_sketches(source: &str, path: Option<&Path>) -> TrackedRender {
    tracked(path, |resolver, directory| {
        let model = model::read(source)?;
        let parameters = model.parameter_source(source);
        let mut rendered = Rendered::default();
        for sketch in &model.sketches {
            let _ = evaluate_sketch(
                &model,
                sketch,
                source,
                &parameters,
                resolver,
                directory,
                &mut rendered,
            )?;
        }
        Ok(rendered)
    })
}

/// Committed model preview with bounded geometry snapshots for viewport History editing.
pub fn render_model_with_history(source: &str, path: Option<&Path>) -> TrackedRender {
    render_model_impl(source, path, None, true)
}

fn render_model_impl(
    source: &str,
    path: Option<&Path>,
    probe: Option<&str>,
    capture: bool,
) -> TrackedRender {
    tracked(path, |resolver, directory| {
        resolve_model(source, resolver, directory, probe, capture, None).map(|(solid, _)| solid)
    })
}

fn resolve_model(
    source: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    probe: Option<&str>,
    capture: bool,
    export: Option<&str>,
) -> Result<(Rendered, Option<String>), String> {
    evaluate_model(
        model::read(source)?,
        source,
        resolver,
        directory,
        probe,
        capture,
        export,
    )
}

fn evaluate_sketch(
    model: &model::Model,
    sketch: &model::Sketch,
    source: &str,
    parameters: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    rendered: &mut Rendered,
) -> Result<Option<[f64; 4]>, String> {
    let origin = sketch.world_translation(model, source);
    let origin: [f64; 3] = sketch_values(
        parameters,
        &origin.each_ref().map(String::as_str),
        resolver,
        directory,
    )?
    .try_into()
    .map_err(|_| "Invalid sketch origin")?;
    let host = sketch
        .attachment
        .as_ref()
        .and_then(|a| model.by_binding(&a.target))
        .map(|f| f.body.id.clone());
    sketch_outline(
        sketch,
        source,
        sketch.basis(origin),
        host,
        |fields| sketch_values(parameters, fields, resolver, directory),
        rendered,
    )
}

/// Evaluate Scadence's finite scalar arithmetic with caller-provided variable values.
pub fn source_number(expression: &str, resolve: impl Fn(&str) -> Option<f64>) -> Option<f64> {
    model::numeric::evaluate(expression, resolve)
}

/// Resolve numeric parameters and arithmetic without the OpenSCAD evaluator.
pub fn source_scalar_evaluator<'a>(
    model: &'a model::Model,
    source: &'a str,
) -> Result<impl Fn(&[&str]) -> Result<Vec<f64>, String> + 'a, String> {
    fn scalar(expression: &str, bindings: &BTreeMap<&str, f64>) -> Result<f64, String> {
        source_number(expression, |name| bindings.get(name).copied())
            .ok_or_else(|| format!("Unsupported sketch scalar expression: {expression}"))
    }
    let mut bindings = BTreeMap::new();
    for (name, span) in model.scalar_bindings() {
        bindings.insert(name, scalar(&source[span], &bindings)?);
    }
    Ok(move |fields: &[&str]| {
        fields
            .iter()
            .map(|field| scalar(field, &bindings))
            .collect()
    })
}

/// Solve and draw sketches with a caller-provided scalar evaluator.
pub fn source_sketches(
    model: &model::Model,
    source: &str,
    evaluate: impl Fn(&[&str]) -> Result<Vec<f64>, String>,
) -> Result<Rendered, String> {
    let mut rendered = Rendered::default();
    for sketch in &model.sketches {
        let origin = sketch.world_translation(model, source);
        let origin = evaluate(&origin.each_ref().map(String::as_str))?
            .try_into()
            .map_err(|_| "Invalid sketch origin")?;
        let host = sketch
            .attachment
            .as_ref()
            .and_then(|a| model.by_binding(&a.target))
            .map(|f| f.body.id.clone());
        sketch_outline(
            sketch,
            source,
            sketch.basis(origin),
            host,
            &evaluate,
            &mut rendered,
        )?;
    }
    Ok(rendered)
}

fn source_prism(
    model: &model::Model,
    source: &str,
    feature: &model::Feature,
    outlines: &[SketchOutline],
    evaluate: &impl Fn(&[&str]) -> Result<Vec<f64>, String>,
) -> Result<Option<model::wall::Prism>, String> {
    use model::{Geometry, wall::Prism};
    let mut base = feature;
    let mut moves = Vec::new();
    while let Geometry::WallMove {
        target,
        wall,
        distance,
    } = &base.geometry
    {
        moves.push((wall, distance));
        base = model.by_binding(target).ok_or("Missing wall target")?;
    }
    let Geometry::Extrude {
        sketch,
        distance,
        face: Some((_, boundary)),
    } = &base.geometry
    else {
        return Ok(None);
    };
    let [spans] = boundary.as_slice() else {
        return Ok(None);
    };
    let Some(outline) = outlines.iter().find(|outline| &outline.id == sketch) else {
        return Ok(None);
    };
    let Some(topology) = outline
        .topology
        .as_ref()
        .filter(|topology| topology.straight_boundary(spans))
    else {
        return Ok(None);
    };
    let paths = topology.resolve(boundary)?;
    let [path] = paths.as_slice() else {
        return Ok(None);
    };
    let Some(mut prism) = Prism::new(
        outline.plane,
        evaluate(&[&source[distance.clone()]])?[0],
        path,
        spans,
    ) else {
        return Ok(None);
    };
    for (wall, distance) in moves.into_iter().rev() {
        prism = prism
            .move_wall(wall, evaluate(&[&source[distance.clone()]])?[0])
            .ok_or("The wall move would collapse the profile")?;
    }
    Ok(Some(prism))
}

/// Rebuild the base and finishes for Move Face without evaluating solids.
pub fn source_move_replay(
    model: &model::Model,
    source: &str,
    step: &model::Feature,
) -> Result<(String, String), String> {
    let replay =
        model::move_face::replay(model, source, step, source_scalar_evaluator(model, source)?)?;
    Ok((replay.source, replay.output))
}

/// Resolve named slot grips without a solid evaluator.
pub fn source_move_slots(
    model: &model::Model,
    source: &str,
    feature: &model::Feature,
    outlines: &[SketchOutline],
) -> Result<Vec<model::MoveSlot>, String> {
    Ok(model::move_face::slots(
        model,
        source,
        feature,
        outlines,
        source_scalar_evaluator(model, source)?,
    ))
}

/// Resolve walls of a convex straight prism directly from the saved profile.
pub fn source_sketch_walls(
    model: &model::Model,
    source: &str,
    feature: &model::Feature,
    outlines: &[SketchOutline],
) -> Result<Vec<model::SketchWall>, String> {
    let evaluate = source_scalar_evaluator(model, source)?;
    Ok(source_prism(model, source, feature, outlines, &evaluate)?
        .map(|prism| prism.walls().collect())
        .unwrap_or_default())
}

/// Resolve potential straight seams from the saved model, without a solid evaluator.
pub fn source_straight_seams(
    model: &model::Model,
    source: &str,
    feature: &model::Feature,
    outlines: &[SketchOutline],
) -> Result<Vec<model::StraightSeam>, String> {
    use model::{straight_seam as seam, wall::Prism};
    let evaluate = source_scalar_evaluator(model, source)?;
    let mut prism = None;
    let mut candidates = Vec::new();
    if let Some(base) = seam::sketch_ancestor(model, feature) {
        if let model::Geometry::Extrude {
            sketch,
            distance,
            face: Some((_, boundary)),
        } = &base.geometry
            && let Some(outline) = outlines.iter().find(|outline| &outline.id == sketch)
            && let Some(topology) = &outline.topology
            && let Ok(paths) = topology.resolve(boundary)
        {
            let height = evaluate(&[&source[distance.clone()]])?[0];
            if let ([spans], [path]) = (boundary.as_slice(), paths.as_slice())
                && topology.straight_boundary(spans)
            {
                prism = Prism::new(outline.plane, height, path, spans);
            } else if paths.len() > 1 {
                candidates.extend(Prism::perforated_seams(
                    outline.plane,
                    height,
                    &paths,
                    boundary,
                    topology,
                ));
            }
        }
        if let Some(prism) = &prism {
            candidates.extend(prism.seam_candidates().chain(prism.corner_seams()));
        }
    } else if let Some(frame) = seam::frame(model, source, feature)
        && let Ok(frame) = evaluate(&frame.each_ref().map(String::as_str))
        && let Ok(frame) = frame.try_into()
    {
        candidates.extend(seam::box_candidates(frame));
    }
    candidates.extend(seam::rectangular_hole_candidates(
        model,
        source,
        feature,
        prism.as_ref(),
        |fields| evaluate(fields).ok(),
    ));
    Ok(candidates)
}

/// Resolve the authored opening references against the current source, not sampled edge indices.
pub fn source_slot_rims(
    model: &model::Model,
    source: &str,
    feature: &model::Feature,
    outlines: &[SketchOutline],
) -> Result<Vec<model::SlotRim>, String> {
    use model::rim::slots;
    let evaluate = source_scalar_evaluator(model, source)?;
    let mut sketch_rims = BTreeMap::new();
    for owner in &model.features {
        let model::Geometry::Extrude {
            sketch,
            distance,
            face: Some((_, boundary)),
        } = &owner.geometry
        else {
            continue;
        };
        let Some(sketch) = model.sketch(sketch) else {
            continue;
        };
        let Some(outline) = outlines.iter().find(|outline| outline.id == sketch.item.id) else {
            continue;
        };
        let Some(paths) = outline
            .topology
            .as_ref()
            .and_then(|topology| topology.resolve(boundary).ok())
        else {
            continue;
        };
        let height = evaluate(&[&source[distance.clone()]])?[0];
        let rims = slots::sketch_openings(
            owner,
            sketch,
            source,
            outline.plane,
            height,
            (&paths, boundary),
            |fields| evaluate(fields).ok(),
        );
        if !rims.is_empty() {
            sketch_rims.insert(owner.binding.as_str(), rims);
        }
    }
    Ok(slots::instances(
        model,
        source,
        feature,
        &sketch_rims,
        |fields| evaluate(fields).ok(),
    ))
}

fn sketch_outline(
    sketch: &model::Sketch,
    source: &str,
    plane: model::SketchPlane,
    host: Option<String>,
    evaluate: impl Fn(&[&str]) -> Result<Vec<f64>, String>,
    rendered: &mut Rendered,
) -> Result<Option<[f64; 4]>, String> {
    let [x, y, _] = plane.origin;
    let mut outline = SketchOutline {
        id: sketch.item.id.clone(),
        plane,
        host,
        contours: vec![],
        open_lines: vec![],
        topology: None,
        topology_error: None,
        constraints: None,
        locked_points: BTreeMap::new(),
    };
    let evaluated = match model::face::geometry(sketch, source, evaluate) {
        Ok(geometry) => geometry,
        Err(message) if !sketch.constraints.is_empty() => {
            rendered.step_issues.insert(
                outline.id.clone(),
                StepIssue {
                    blocked: false,
                    message,
                },
            );
            // Keep the plane available for repair without exposing invalid geometry.
            rendered.outline.push(outline);
            return Ok(None);
        }
        Err(message) => return Err(message),
    };
    let bounds = if sketch.attachment.is_none() {
        sketch
            .single_profile()
            .and_then(|i| evaluated.outlines.get(i))
            .and_then(|(closed, path)| (*closed).then_some(path))
            .and_then(|path| model::face::rectangle_bounds(path, [x, y]))
    } else {
        None
    };
    outline.constraints = evaluated.constraints;
    for (closed, path) in evaluated.outlines {
        let line = path
            .into_iter()
            .map(|uv| plane.world(uv).map(|p| p as f32))
            .collect();
        if closed {
            outline.contours.push(line);
        } else {
            outline.open_lines.push(line);
        }
    }
    match evaluated.topology {
        Ok(topology) => {
            for relation in &sketch.constraints {
                if relation.kind == model::sketch_constraints::Kind::Fixed
                    && let [reference] = relation.refs.as_slice()
                    && let [path] = topology.constraint_paths(reference).as_slice()
                    && let [point] = path.as_slice()
                {
                    outline.locked_points.insert(reference.clone(), *point);
                }
            }
            outline.topology = Some(topology);
        }
        Err(message) => outline.topology_error = Some(message),
    }
    rendered.outline.push(outline);
    Ok(bounds)
}

fn evaluate_model(
    model: model::Model,
    source: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    probe: Option<&str>,
    capture: bool,
    export: Option<&str>,
) -> Result<(Rendered, Option<String>), String> {
    let (solid, profiles) = {
        let mut moved_needed = BTreeSet::new();
        let pairs = if capture {
            treatment_pairs(&model, &mut moved_needed)
        } else {
            Vec::new()
        };
        let needed: BTreeSet<_> = pairs
            .iter()
            .flat_map(|(_, after, before)| [*after, *before])
            .collect();
        let mut snapshots: BTreeMap<&str, Arc<Mesh>> = BTreeMap::new();
        let mut snapshot_triangles = 0;
        let mut solid = Rendered {
            mesh: Mesh::default(),
            diagnostics: String::new(),
            outline: Vec::new(),
            bodies: Vec::new(),
            overlaps: Vec::new(),
            sketch_walls: BTreeMap::new(),
            slot_rims: BTreeMap::new(),
            move_slots: BTreeMap::new(),
            straight_seams: BTreeMap::new(),
            treatment_views: Vec::new(),
            step_issues: BTreeMap::new(),
            failed_bodies: BTreeSet::new(),
        };
        let parameters = model.parameter_source(source);
        let mut rectangular_sketches = BTreeMap::new();
        for sketch in &model.sketches {
            if let Some(bounds) = evaluate_sketch(
                &model,
                sketch,
                source,
                &parameters,
                resolver,
                directory,
                &mut solid,
            )? {
                rectangular_sketches.insert(sketch.item.id.as_str(), bounds);
            }
        }
        let mut profiles = model::ResolvedProfiles::default();
        let seam_targets: BTreeSet<_> = model
            .features
            .iter()
            .filter_map(|feature| {
                if let model::Geometry::SeamTreatment { target, .. } = &feature.geometry {
                    Some(target.as_str())
                } else {
                    None
                }
            })
            .collect();
        let mut seams: BTreeMap<&str, Vec<model::StraightSeam>> = BTreeMap::new();
        let sketch_face_targets: BTreeSet<_> = model
            .features
            .iter()
            .filter_map(|feature| match &feature.geometry {
                model::Geometry::SolidExtrude {
                    target,
                    sketch_backed: true,
                    ..
                } => Some(target.as_str()),
                _ => None,
            })
            .collect();
        let mut disconnected = BTreeSet::new();
        let mut rectangular_bodies = BTreeSet::new();
        let mut prisms: BTreeMap<&str, model::wall::Prism> = BTreeMap::new();
        let mut perforated_rims: BTreeMap<&str, Vec<model::StraightSeam>> = BTreeMap::new();
        let mut sketch_slots = BTreeMap::new();
        let mut moved_slots = BTreeMap::new();
        let mut moved_rims = BTreeMap::new();
        let mut moved_treatments = Vec::new();
        for feature in &model.features {
            if model::inputs(feature).any(|binding| solid.step_issues.contains_key(binding)) {
                solid.step_issues.insert(
                    feature.binding.clone(),
                    StepIssue {
                        blocked: true,
                        message: "Blocked by an earlier feature".into(),
                    },
                );
                continue;
            }
            if matches!(feature.geometry, model::Geometry::MoveFace { .. }) {
                let replay = (|| {
                    let replay = model::move_face::replay(&model, source, feature, |fields| {
                        sketch_values(&parameters, fields, resolver, directory)
                    })?;
                    let (mut result, code) = resolve_model(
                        &replay.source,
                        resolver,
                        directory,
                        None,
                        moved_needed.contains(feature.binding.as_str()),
                        Some(&replay.output),
                    )?;
                    if let Some((binding, issue)) =
                        result.step_issues.iter().find(|(_, issue)| !issue.blocked)
                    {
                        return Err(format!(
                            "Move Face could not rebuild {binding}: {}",
                            issue.message
                        ));
                    }
                    if !result.diagnostics.is_empty() || result.mesh.is_empty() {
                        return Err("Move Face did not produce a valid body".into());
                    }
                    let body = &feature.body.id;
                    for view in result.treatment_views.drain(..) {
                        let triangles = view.before.triangle_count() + view.after.triangle_count();
                        if snapshot_triangles + triangles <= 400_000 {
                            snapshot_triangles += triangles;
                            moved_treatments.push(view);
                        }
                    }
                    moved_slots.insert(
                        feature.binding.as_str(),
                        result.move_slots.remove(body).unwrap_or_default(),
                    );
                    moved_rims.insert(
                        feature.binding.as_str(),
                        result.slot_rims.remove(body).unwrap_or_default(),
                    );
                    Ok(format!(
                        "module scadence_resized() {{ {} }} scadence_resized();",
                        code.unwrap()
                    ))
                })();
                match replay {
                    Ok(code) => {
                        profiles.moved_faces.insert(feature.binding.clone(), code);
                    }
                    Err(message) => {
                        solid.step_issues.insert(
                            feature.binding.clone(),
                            StepIssue {
                                blocked: false,
                                message,
                            },
                        );
                        continue;
                    }
                }
            }
            if let model::Geometry::SolidExtrude {
                target,
                face,
                sketch_backed: true,
                mode,
                distance,
            } = &feature.geometry
            {
                if model
                    .by_binding(target)
                    .is_some_and(|body| body.uses_finished_cap(&model))
                {
                    // Evaluate the named cap on the actual treated body. Replaying the
                    // initial sketch here would silently drop the prior edge treatments.
                    let previous = render(
                        &model.lower_resolved(source, target, &profiles),
                        resolver,
                        directory,
                        &[],
                    )?;
                    let resolved = sketch_values(
                        &parameters,
                        &[&source[distance.clone()]],
                        resolver,
                        directory,
                    )
                    .and_then(|values| {
                        model::finished_cap::emit(target, &previous.mesh, *face, values[0], *mode)
                    });
                    match resolved {
                        Ok(code) => {
                            profiles.finished_caps.insert(feature.binding.clone(), code);
                        }
                        Err(message) => {
                            solid.step_issues.insert(
                                feature.binding.clone(),
                                StepIssue {
                                    blocked: false,
                                    message,
                                },
                            );
                            continue;
                        }
                    }
                } else {
                    let rectangular = rectangular_bodies.contains(target.as_str());
                    let error = if disconnected.contains(target.as_str()) {
                        Some("Cap Extrude needs one connected sketch region")
                    } else if !rectangular
                        && !matches!(face, model::BoxFace::Top | model::BoxFace::Bottom)
                    {
                        Some("Side-face Extrude needs a rectangular sketch profile")
                    } else {
                        None
                    };
                    if let Some(message) = error {
                        solid.step_issues.insert(
                            feature.binding.clone(),
                            StepIssue {
                                blocked: false,
                                message: message.into(),
                            },
                        );
                        continue;
                    }
                    if rectangular {
                        rectangular_bodies.insert(feature.binding.as_str());
                    }
                    if let Some(prism) = prisms.get(target.as_str()).cloned()
                        && let Ok(values) = sketch_values(
                            &parameters,
                            &[&source[distance.clone()]],
                            resolver,
                            directory,
                        )
                        && let Some(prism) = prism.move_cap(*face, values[0], *mode)
                    {
                        prisms.insert(feature.binding.as_str(), prism);
                    }
                }
            }
            if let model::Geometry::WallMove {
                target,
                wall,
                distance,
            } = &feature.geometry
            {
                let values = sketch_values(
                    &parameters,
                    &[&source[distance.clone()]],
                    resolver,
                    directory,
                );
                if let Some(prism) = prisms.get(target.as_str()).cloned()
                    && let Ok(values) = values
                    && let Some(prism) = prism.move_wall(wall, values[0])
                {
                    profiles
                        .wall_moves
                        .insert(feature.binding.clone(), prism.clone());
                    prisms.insert(feature.binding.as_str(), prism);
                } else {
                    solid.step_issues.insert(feature.binding.clone(), StepIssue {
                        blocked: false,
                        message: "Move a straight wall of a convex profile without collapsing or crossing its edges".into(),
                    });
                    continue;
                }
            }
            if let model::Geometry::Extrude {
                sketch,
                face,
                distance,
            } = &feature.geometry
            {
                let needed = sketch_face_targets.contains(feature.binding.as_str());
                let rectangle = if let Some((_, boundary)) = face {
                    let outline = solid
                        .outline
                        .iter()
                        .find(|outline| &outline.id == sketch)
                        .expect("parsed sketch");
                    let resolved = outline
                        .topology
                        .as_ref()
                        .ok_or_else(|| {
                            outline
                                .topology_error
                                .clone()
                                .unwrap_or_else(|| "No selectable faces".into())
                        })
                        .and_then(|topology| topology.resolve(boundary));
                    let paths = match resolved {
                        Ok(paths) => paths,
                        Err(message) => {
                            solid.step_issues.insert(
                                feature.binding.clone(),
                                StepIssue {
                                    blocked: false,
                                    message,
                                },
                            );
                            continue;
                        }
                    };
                    if needed && !model::face::one_connected_profile(&paths) {
                        disconnected.insert(feature.binding.as_str());
                    }
                    if let ([spans], [path]) = (boundary.as_slice(), paths.as_slice())
                        && outline
                            .topology
                            .as_ref()
                            .is_some_and(|t| t.straight_boundary(spans))
                        && let Ok(values) = sketch_values(
                            &parameters,
                            &[&source[distance.clone()]],
                            resolver,
                            directory,
                        )
                        && let Some(prism) =
                            model::wall::Prism::new(outline.plane, values[0], path, spans)
                    {
                        prisms.insert(feature.binding.as_str(), prism);
                    }
                    if paths.len() > 1
                        && let Some(topology) = &outline.topology
                        && let Ok(values) = sketch_values(
                            &parameters,
                            &[&source[distance.clone()]],
                            resolver,
                            directory,
                        )
                    {
                        let rims = model::wall::Prism::perforated_seams(
                            outline.plane,
                            values[0],
                            &paths,
                            boundary,
                            topology,
                        );
                        if !rims.is_empty() {
                            perforated_rims.insert(feature.binding.as_str(), rims);
                        }
                        let openings = model::rim::slots::sketch_openings(
                            feature,
                            model.sketch(sketch).expect("parsed sketch"),
                            source,
                            outline.plane,
                            values[0],
                            (&paths, boundary),
                            |fields| sketch_values(&parameters, fields, resolver, directory).ok(),
                        );
                        if !openings.is_empty() {
                            sketch_slots.insert(feature.binding.as_str(), openings);
                        }
                    }
                    profiles
                        .polygons
                        .insert(feature.binding.clone(), model::face::polygon(&paths));
                    if let [path] = paths.as_slice() {
                        model::face::rectangle_bounds(
                            path,
                            [outline.plane.origin[0], outline.plane.origin[1]],
                        )
                    } else {
                        None
                    }
                } else {
                    let rectangle = rectangular_sketches.get(sketch.as_str()).copied();
                    if rectangle.is_some()
                        && model
                            .sketch(sketch)
                            .is_some_and(|profile| profile.drawings.len() == 1)
                        && let Some(outline) =
                            solid.outline.iter().find(|outline| &outline.id == sketch)
                        && let Some(topology) = &outline.topology
                        && let Ok(paths) = topology.boundary(&[0].into())
                        && let Ok(points) = topology.resolve(&paths)
                        && let ([spans], [path]) = (paths.as_slice(), points.as_slice())
                        && let Ok(values) = sketch_values(
                            &parameters,
                            &[&source[distance.clone()]],
                            resolver,
                            directory,
                        )
                        && let Some(prism) =
                            model::wall::Prism::new(outline.plane, values[0], path, spans)
                    {
                        prisms.insert(feature.binding.as_str(), prism);
                    }
                    rectangle
                };
                if needed && let Some(bounds) = rectangle {
                    profiles.rectangles.insert(feature.binding.clone(), bounds);
                    rectangular_bodies.insert(feature.binding.as_str());
                }
            }
            if let model::Geometry::EdgeTreatment {
                kind,
                target,
                edges,
                amount,
            } = &feature.geometry
                && model.treatment_suppression(&feature.binding) != Some(true)
            {
                let [x, y, z] = model::edge_treatment::size(&model, source, target);
                let fields = [x.as_str(), y.as_str(), z.as_str(), &source[amount.clone()]];
                let fits =
                    sketch_values(&parameters, &fields, resolver, directory).is_ok_and(|values| {
                        let [x, y, z, distance] = values[..] else {
                            return false;
                        };
                        edges.iter().all(|edge| edge.fits(distance, [x, y, z]))
                    });
                if !fits {
                    solid.step_issues.insert(
                        feature.binding.clone(),
                        StepIssue {
                            blocked: false,
                            message: format!(
                                "{} [{}]: {}",
                                kind.label(),
                                feature.binding,
                                kind.limit_message()
                            ),
                        },
                    );
                    continue;
                }
            }
            if let model::Geometry::RimTreatment {
                target,
                amount,
                kind,
                openings,
                planar,
            } = &feature.geometry
                && model.treatment_suppression(&feature.binding) != Some(true)
            {
                let evaluated =
                    |fields: &[&str]| sketch_values(&parameters, fields, resolver, directory).ok();
                let mut issue = None;
                if let Some(reference) = planar {
                    let previous = render(
                        &model.lower_resolved(source, target, &profiles),
                        resolver,
                        directory,
                        &[],
                    )?;
                    match evaluated(&[&source[amount.clone()]])
                        .ok_or("Invalid planar rim amount".into())
                        .and_then(|amount| {
                            model::planar_rim::emit(
                                target,
                                &previous.mesh,
                                *reference,
                                amount[0],
                                *kind,
                            )
                        }) {
                        Ok(code) => {
                            profiles.planar_rims.insert(feature.binding.clone(), code);
                        }
                        Err(message) => issue = Some(message),
                    }
                } else if openings.is_empty() {
                    let (_, height, radius) =
                        model::rim::dimensions(&model, source, target).expect("parsed outer rim");
                    if !evaluated(&[&source[amount.clone()], &height, &radius])
                        .is_some_and(|v| v[0].is_finite() && v[0] > 0. && v[0] < v[1].min(v[2]))
                    {
                        issue = Some(format!(
                            "{} must be positive and smaller than the plate thickness and rim radius",
                            kind.field()
                        ));
                    }
                } else {
                    let target = model.by_binding(target).expect("parsed rim target");
                    let candidates = model::rim::slots::instances(
                        &model,
                        source,
                        target,
                        &sketch_slots,
                        evaluated,
                    );
                    let amount = evaluated(&[&source[amount.clone()]]).map(|v| v[0]);
                    let mut resolved = Vec::new();
                    for reference in openings {
                        let found = candidates
                            .iter()
                            .find(|rib| rib.reference.origin == reference.origin);
                        let Some(mut found) = found.cloned() else {
                            issue = Some(
                                "Selected opening rim no longer matches a through opening".into(),
                            );
                            break;
                        };
                        if !amount.is_some_and(|d| {
                            d.is_finite() && d > 0. && d < found.radius.min(found.thickness)
                        }) {
                            issue = Some(format!(
                                "{} must be positive and smaller than the plate thickness and rim radius",
                                kind.field()
                            ));
                            break;
                        }
                        found.reference.end = reference.end;
                        resolved.push(found);
                    }
                    if issue.is_none() {
                        let previous;
                        let mesh = if let Some(mesh) = snapshots.get(target.binding.as_str()) {
                            mesh.as_ref()
                        } else {
                            previous = render(
                                &model.lower_resolved(source, &target.binding, &profiles),
                                resolver,
                                directory,
                                &[],
                            )?;
                            &previous.mesh
                        };
                        let (edges, tolerance) =
                            model::rim::slots::cap_segments(mesh, resolved[0].height);
                        if let Some(broken) = resolved
                            .iter()
                            .find(|rim| !rim.matches_mesh_lip(rim.reference.end, &edges, tolerance))
                        {
                            issue = Some(
                                if broken.reference.end.is_some() {
                                    "Selected rounded end no longer matches a complete slot arc"
                                } else {
                                    "Selected opening rim no longer matches one complete edge loop"
                                }
                                .into(),
                            );
                        } else {
                            profiles.slot_rims.insert(feature.binding.clone(), resolved);
                        }
                    }
                }
                if let Some(message) = issue {
                    solid.step_issues.insert(
                        feature.binding.clone(),
                        StepIssue {
                            blocked: false,
                            message,
                        },
                    );
                    continue;
                }
            }
            if let model::Geometry::SeamTreatment {
                kind,
                target,
                references,
                amount,
            } = &feature.geometry
                && model.treatment_suppression(&feature.binding) != Some(true)
            {
                let mut selected = Vec::new();
                for reference in references {
                    let matched = seams
                        .get(target.as_str())
                        .and_then(|items| items.iter().find(|seam| &seam.reference == reference));
                    if let Some(seam) = matched {
                        selected.push(seam.clone());
                    } else {
                        solid.step_issues.insert(
                            feature.binding.clone(),
                            StepIssue {
                                blocked: false,
                                message: format!(
                                    "The {} seam no longer matches one complete straight edge",
                                    reference.label()
                                ),
                            },
                        );
                        break;
                    }
                }
                if selected.len() != references.len() {
                    continue;
                }
                let limit = selected
                    .iter()
                    .map(|seam| seam.limit)
                    .fold(f64::INFINITY, f64::min);
                let distance =
                    sketch_values(&parameters, &[&source[amount.clone()]], resolver, directory)
                        .ok()
                        .map(|v| v[0])
                        .filter(|d| d.is_finite() && *d > 0. && *d < limit);
                let Some(distance) = distance else {
                    solid.step_issues.insert(feature.binding.clone(),StepIssue {
                        blocked:false,
                        message:format!("{} must be positive and smaller than the available setback ({limit:.4} mm)",kind.field()),
                    });
                    continue;
                };
                profiles
                    .seam_cuts
                    .insert(feature.binding.clone(), (selected, distance));
            }
            let split = matches!(feature.geometry, model::Geometry::Split { .. });
            let kept = match feature.geometry {
                model::Geometry::Boolean {
                    op, removed: false, ..
                } => Some(op),
                _ => None,
            };
            let seam_target = seam_targets.contains(feature.binding.as_str());
            let snapshot = needed.contains(feature.binding.as_str());
            if !split && kept.is_none() && !model.is_current(feature) && !seam_target && !snapshot {
                continue;
            }
            let result = render(
                &model.lower_resolved(source, &feature.binding, &profiles),
                resolver,
                directory,
                &[],
            )
            .map_err(|error| format!("{} · {}: {error}", feature.operation(), feature.body.name))?;
            if split && result.mesh.is_empty() {
                return Err(format!(
                    "Split [{}]: the cutting plane no longer crosses the target body.",
                    feature.binding
                ));
            }
            if let Some(op) = kept
                && result.mesh.is_empty()
            {
                let reason = match op {
                    model::SolidOperation::Subtract => "the cutter removes the entire target body",
                    model::SolidOperation::Intersect => "the bodies do not overlap",
                    model::SolidOperation::Union => "the union has no material",
                };
                return Err(format!("{} [{}]: {reason}.", op.label(), feature.binding));
            }
            if model.is_current(feature) || seam_target {
                let ancestor = model::straight_seam::sketch_ancestor(&model, feature);
                let prism = ancestor.and_then(|ancestor| prisms.get(ancestor.binding.as_str()));
                let mut candidates = if let Some(prism) = prism {
                    prism
                        .seam_candidates()
                        .chain(prism.corner_seams())
                        .collect()
                } else if let Some(rims) =
                    ancestor.and_then(|ancestor| perforated_rims.get(ancestor.binding.as_str()))
                {
                    rims.clone()
                } else if let Some(frame) = model::straight_seam::frame(&model, source, feature)
                    && let Ok(values) = sketch_values(
                        &parameters,
                        &frame.each_ref().map(String::as_str),
                        resolver,
                        directory,
                    )
                    && let Ok(frame) = values.try_into()
                {
                    model::straight_seam::box_candidates(frame)
                } else {
                    Vec::new()
                };
                candidates.extend(model::straight_seam::rectangular_hole_candidates(
                    &model,
                    source,
                    feature,
                    prism,
                    |fields| sketch_values(&parameters, fields, resolver, directory).ok(),
                ));
                candidates.retain_mut(|seam| seam.resolve_on_mesh(&result.mesh));
                if model.is_current(feature) && !candidates.is_empty() {
                    solid
                        .straight_seams
                        .insert(feature.body.id.clone(), candidates.clone());
                }
                if seam_target {
                    seams.insert(feature.binding.as_str(), candidates);
                }
            }
            if snapshot
                && !result.mesh.is_empty()
                && result.diagnostics.is_empty()
                && snapshot_triangles + result.mesh.triangle_count() <= 400_000
            {
                snapshot_triangles += result.mesh.triangle_count();
                snapshots.insert(feature.binding.as_str(), Arc::new(result.mesh.clone()));
            }
            if !model.is_current(feature) {
                continue;
            }
            if result.mesh.is_empty()
                && let model::Geometry::Boolean {
                    op, removed: true, ..
                } = feature.geometry
            {
                if !solid.diagnostics.is_empty() {
                    solid.diagnostics.push('\n');
                }
                solid.diagnostics.push_str(match op {
                    model::SolidOperation::Subtract => {
                        "Subtract: the cutter does not overlap the target; no removed piece."
                    }
                    model::SolidOperation::Intersect => {
                        "Intersect: the cutter covers the target; no removed piece."
                    }
                    model::SolidOperation::Union => {
                        unreachable!("Union does not have a removed piece")
                    }
                });
            }
            if solid.mesh.triangle_count() + result.mesh.triangle_count() > 1_000_000 {
                return Err("The model exceeds the preview triangle limit.".into());
            }
            let base = solid.mesh.positions.len() as u32;
            solid.mesh.positions.extend(&result.mesh.positions);
            solid.mesh.normals.extend(&result.mesh.normals);
            solid
                .mesh
                .indices
                .extend(result.mesh.indices.iter().map(|index| base + index));
            if !result.diagnostics.is_empty() {
                if !solid.diagnostics.is_empty() {
                    solid.diagnostics.push('\n');
                }
                solid.diagnostics.push_str(&result.diagnostics);
            }
            if !result.mesh.indices.is_empty() {
                if let Some(prism) = prisms.get(feature.binding.as_str()) {
                    solid
                        .sketch_walls
                        .insert(feature.body.id.clone(), prism.walls().collect());
                }
                let slots = moved_rims
                    .remove(feature.binding.as_str())
                    .unwrap_or_else(|| {
                        model::rim::slots::instances(
                            &model,
                            source,
                            feature,
                            &sketch_slots,
                            |fields| sketch_values(&parameters, fields, resolver, directory).ok(),
                        )
                    });
                let handles = moved_slots
                    .remove(feature.binding.as_str())
                    .unwrap_or_else(|| {
                        model::move_face::slots(&model, source, feature, &solid.outline, |fields| {
                            sketch_values(&parameters, fields, resolver, directory)
                        })
                    });
                if !handles.is_empty() {
                    solid.move_slots.insert(feature.body.id.clone(), handles);
                }
                if !slots.is_empty() {
                    solid.slot_rims.insert(feature.body.id.clone(), slots);
                }
                solid.bodies.push((feature.body.id.clone(), result.mesh));
            }
        }
        if let Some(id) = probe
            && let Some(target) = model.feature(id)
            && let Some((_, mesh)) = solid.bodies.iter().find(|(body, _)| body == id)
        {
            let target_bounds = mesh_bounds(mesh);
            let target_volume = mesh_volume(mesh);
            let modules = model.lower_resolved(source, "", &profiles);
            for (id, neighbor) in &solid.bodies {
                let Some(other) = model
                    .feature(id)
                    .filter(|f| f.body.id != target.body.id && !f.body.hidden)
                else {
                    continue;
                };
                let (lo, hi) = mesh_bounds(neighbor);
                if !(0..3).all(|axis| {
                    lo[axis].max(target_bounds.0[axis]) < hi[axis].min(target_bounds.1[axis])
                }) {
                    continue;
                }
                let intersection = format!(
                    "{modules}\nintersection() {{ scadence_body_{}(); scadence_body_{}(); }}",
                    target.binding, other.binding
                );
                let overlap = render(&intersection, resolver, directory, &[])?;
                // Ignore numerical dust relative to the smaller usable solid, not to the world units.
                let tolerance = 1e-8 * target_volume.min(mesh_volume(neighbor));
                if mesh_volume(&overlap.mesh) > tolerance {
                    solid.overlaps.push(Overlap {
                        id: id.clone(),
                        binding: other.binding.clone(),
                        name: other.body.name.clone(),
                    });
                }
            }
        }
        solid.treatment_views = pairs
            .into_iter()
            .filter_map(|(body, binding, source)| {
                Some(TreatmentView {
                    body: body.into(),
                    binding: binding.into(),
                    rim: model.by_binding(binding).is_some_and(|step| {
                        matches!(step.geometry, model::Geometry::RimTreatment { .. })
                    }),
                    slot_drawing: model
                        .by_binding(binding)
                        .and_then(|step| match &step.geometry {
                            model::Geometry::RimTreatment {
                                planar: Some(rim), ..
                            } => {
                                let axis = rim.face.orientation().0;
                                let mut slots = solid.move_slots.get(body)?.iter().filter(|slot| {
                                    slot.inner == rim.inner
                                        && slot.plane.normal()[axis].abs() > 0.99
                                });
                                let slot = slots.next()?;
                                slots.next().is_none().then(|| slot.drawing.clone())
                            }
                            model::Geometry::RimTreatment { openings, .. } => {
                                let [rim] = openings.as_slice() else {
                                    return None;
                                };
                                if let model::rim::slots::SlotOrigin::Sketch { drawing, .. } =
                                    &rim.origin
                                {
                                    Some(drawing.clone())
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        }),
                    before: snapshots.get(source)?.clone(),
                    after: snapshots.get(binding)?.clone(),
                })
            })
            .chain(moved_treatments)
            .collect();
        solid.failed_bodies.extend(
            model
                .bodies()
                .filter(|f| solid.step_issues.contains_key(&f.binding))
                .map(|f| f.body.id.clone()),
        );
        (solid, profiles)
    };
    let code = export.map(|binding| model.lower_resolved(source, binding, &profiles));
    Ok((solid, code))
}

fn mesh_bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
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

/// Geometric volume estimated from the triangles of a closed mesh.
pub fn mesh_volume(mesh: &Mesh) -> f64 {
    let Some(origin) = mesh.positions.first() else {
        return 0.;
    };
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| {
                std::array::from_fn::<_, 3, _>(|j| {
                    f64::from(mesh.positions[i as usize][j]) - f64::from(origin[j])
                })
            });
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.
        })
        .sum::<f64>()
        .abs()
}

#[derive(Debug, PartialEq)]
pub struct SketchOutline {
    pub id: String,
    pub plane: model::SketchPlane,
    pub host: Option<String>,
    pub contours: Vec<Vec<[f32; 3]>>,
    pub open_lines: Vec<Vec<[f32; 3]>>,
    pub topology: Option<model::face::Topology>,
    pub topology_error: Option<String>,
    pub constraints: Option<model::sketch_constraints::Report>,
    pub locked_points: BTreeMap<String, model::face::Point>,
}

#[derive(Debug)]
pub struct StepIssue {
    pub blocked: bool,
    pub message: String,
}

// Read full-precision values from evaluator IR. OpenSCAD echo truncates to six digits,
// which can move an otherwise connected junction off its curve.
/// Finish steps whose before/after geometry identifies a currently pickable treatment.
pub fn visible_treatments(model: &model::Model) -> Vec<(&str, &str)> {
    treatment_pairs(model, &mut BTreeSet::new())
        .into_iter()
        .map(|(body, binding, _)| (body, binding))
        .collect()
}

fn treatment_pairs<'a>(
    model: &'a model::Model,
    moved: &mut BTreeSet<&'a str>,
) -> Vec<(&'a str, &'a str, &'a str)> {
    let mut pairs = Vec::new();
    for current in model.bodies().filter(|feature| !feature.body.hidden) {
        let mut step = current;
        let mut count = 0;
        loop {
            let target = match &step.geometry {
                model::Geometry::MoveFace { .. } => {
                    // Earlier witnesses must be replayed in the resized shape's frame.
                    moved.insert(step.binding.as_str());
                    break;
                }
                model::Geometry::EdgeTreatment { target, .. }
                | model::Geometry::RimTreatment { target, .. }
                | model::Geometry::SeamTreatment { target, .. } => {
                    pairs.push((
                        current.body.id.as_str(),
                        step.binding.as_str(),
                        target.as_str(),
                    ));
                    count += 1;
                    if count >= 8 {
                        break;
                    }
                    target
                }
                model::Geometry::Boolean {
                    op: model::SolidOperation::Subtract,
                    target,
                    removed: false,
                    ..
                } => target,
                _ => break,
            };
            let Some(previous) = model.by_binding(target) else {
                break;
            };
            step = previous;
        }
    }
    pairs
}

/// Check a proposed source edit without rebuilding solid bodies.
pub fn check_sketch_constraints(source: &str, id: &str) -> Result<(), String> {
    let model = model::read(source)?;
    let sketch = model.sketch(id).ok_or("Missing sketch")?;
    let parameters = model.parameter_source(source);
    model::face::geometry(sketch, source, |fields| {
        sketch_values(&parameters, fields, &NullResolver, "")
    })
    .map(|_| ())
}

fn sketch_values(
    parameters: &str,
    fields: &[&str],
    resolver: &dyn FileResolver,
    directory: &str,
) -> Result<Vec<f64>, String> {
    use openrscad_ir::Node;
    fn collect(node: &Node, numbers: &mut Vec<f64>) -> Option<()> {
        match node {
            Node::Provenance { child, .. } => collect(child, numbers),
            Node::Group(children) => children
                .iter()
                .try_for_each(|child| collect(child, numbers)),
            Node::Translate { v, .. } if v.iter().all(|n| n.is_finite()) => {
                numbers.extend(v);
                Some(())
            }
            _ => None,
        }
    }
    use std::fmt::Write as _;
    let mut code = parameters.to_owned();
    for group in fields.chunks(3) {
        let mut v = ["0"; 3];
        v[..group.len()].copy_from_slice(group);
        let [x, y, z] = v;
        write!(code, "translate([{x},{y},{z}]) square(1);").unwrap();
    }
    let output = evaluate(&code, resolver, directory, &[])?;
    let mut numbers = Vec::new();
    if collect(&output.node, &mut numbers).is_none()
        || numbers.len() != fields.len().div_ceil(3) * 3
    {
        return Err("Sketch coordinates and dimensions must be finite numbers".into());
    }
    numbers.truncate(fields.len());
    Ok(numbers)
}

fn with_resolver<T>(
    path: Option<&Path>,
    files: &DiskFiles,
    work: impl FnOnce(&dyn FileResolver, &str) -> Result<T, String>,
) -> Result<T, String> {
    let Some(path) = path else {
        return work(&NullResolver, "");
    };
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let directory = path
        .parent()
        .and_then(Path::to_str)
        .ok_or("The SCAD directory is not valid UTF-8.")?;
    work(files, directory)
}

fn tracked(
    path: Option<&Path>,
    work: impl FnOnce(&dyn FileResolver, &str) -> Result<Rendered, String>,
) -> TrackedRender {
    let files = DiskFiles::default();
    let result = with_resolver(path, &files, work);
    TrackedRender {
        result,
        dependencies: files.dependencies.into_inner(),
    }
}

fn evaluate(
    source: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    overrides: &[(String, ParamValue)],
) -> Result<openrscad_eval::EvalOutput, String> {
    let mut program = openrscad_syntax::parse(source)
        .map_err(|e| format!("Syntax error on line {}: {e}", line(source, e.span.start)))?;
    // Patch the in-memory AST so the normal bounded evaluator can still be used.
    for stmt in &mut program {
        if let Stmt::Assign { name, value } = &mut stmt.node
            && let Some((_, replacement)) = overrides.iter().find(|(key, _)| key == name)
        {
            *value = match replacement {
                ParamValue::Number(n) => Expr::Number(*n),
                ParamValue::Bool(b) => Expr::Bool(*b),
                _ => continue,
            };
        }
    }
    openrscad_eval::eval_program_with_budget(&program, resolver, directory, EVALUATION_BUDGET)
        .map_err(|e| match &e.span {
            Some(span) => format!("Evaluation error on line {}: {e}", line(source, span.start)),
            None => format!("Evaluation error: {e}"),
        })
}

fn render(
    source: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    overrides: &[(String, ParamValue)],
) -> Result<Rendered, String> {
    let evaluated = evaluate(source, resolver, directory, overrides)?;
    let (mesh, geometry) = openrscad_geom::render_cached_diag(
        &evaluated.node,
        &ManifoldKernel::new(),
        &mut GeomCache::new(),
    )
    .map_err(|e| format!("Geometry error: {e}"))?;
    if !geometry.errors.is_empty() {
        return Err(format!("Geometry error: {}", geometry.errors.join("\n")));
    }
    let mesh = if mesh.tris.is_empty() {
        Mesh::default()
    } else {
        Mesh::from_triangles(&mesh.verts, &mesh.tris).map_err(|e| e.to_string())?
    };
    let diagnostics = evaluated
        .echoes
        .into_iter()
        .chain(
            evaluated
                .warnings
                .into_iter()
                .map(|w| format!("Warning: {}", w.message)),
        )
        .chain(
            geometry
                .warnings
                .into_iter()
                .map(|w| format!("Warning: {w}")),
        )
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Rendered {
        mesh,
        diagnostics,
        outline: Vec::new(),
        step_issues: BTreeMap::new(),
        failed_bodies: BTreeSet::new(),
        bodies: Vec::new(),
        overlaps: Vec::new(),
        sketch_walls: BTreeMap::new(),
        slot_rims: BTreeMap::new(),
        move_slots: BTreeMap::new(),
        straight_seams: BTreeMap::new(),
        treatment_views: Vec::new(),
    })
}

fn line(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset.min(source.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

#[derive(Default)]
struct DiskFiles {
    dependencies: RefCell<BTreeSet<PathBuf>>,
    unavailable: RefCell<BTreeSet<PathBuf>>,
    pathless: bool,
}

pub fn dependency_path(path: &Path) -> PathBuf {
    path.canonicalize()
        .ok()
        .or_else(|| Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?)))
        .unwrap_or_else(|| path.to_owned())
}

impl DiskFiles {
    fn track(&self, path: &str, from_dir: &str) -> PathBuf {
        let file = Path::new(from_dir).join(path);
        self.dependencies
            .borrow_mut()
            .insert(dependency_path(&file));
        file
    }

    fn read<T>(
        &self,
        path: &str,
        from_dir: &str,
        read: impl FnOnce(&Path) -> Option<T>,
    ) -> Option<T> {
        let file = if self.pathless {
            PathBuf::from(path)
        } else {
            self.track(path, from_dir)
        };
        let result = if self.pathless { None } else { read(&file) };
        if result.is_none() {
            self.unavailable.borrow_mut().insert(file);
        }
        result
    }
}

impl FileResolver for DiskFiles {
    fn load(&self, path: &str, from_dir: &str) -> Option<LoadedFile> {
        self.read(path, from_dir, |file| {
            Some(LoadedFile {
                key: file.canonicalize().ok()?.to_str()?.into(),
                source: fs::read_to_string(file).ok()?,
                dir: file.parent()?.to_str()?.into(),
            })
        })
    }

    fn load_bytes(&self, path: &str, from_dir: &str) -> Option<Vec<u8>> {
        self.read(path, from_dir, |file| fs::read(file).ok())
    }
}

#[cfg(test)]
mod tests {
    const OVERLAP_BASE: &str = "// scadence-model:1\nconst plate = box({ size: [10,10,10] });\nconst resized = extrude(plate.face(\"right\"), { distance: 5 });\n";

    #[test]
    fn face_overlap_needs_shared_volume_and_a_visible_neighbor() {
        let source = format!(
            r#"{OVERLAP_BASE}
const touching = box({{ at: [15,0,0], size: [8,10,10] }});
const beyond = box({{ at: [19,0,0], size: [5,10,10] }});
const tip = rectangle({{ at: [14.9,9.9], size: [1.2,1.2], cornerRadius: 0.6 }});
const boundsOnly = extrude(tip, {{ distance: 10 }});
const hidden = box({{ at: [12,0,0], size: [6,10,10] }});
view({{ items: {{ hidden: {{ visible: false }} }} }});
"#
        );
        assert!(
            super::render_model_draft(&source, None, Some("plate"))
                .result
                .unwrap()
                .overlaps
                .is_empty()
        );

        let source = format!(
            "{source}\nconst near = box({{ at: [12,0,0], size: [6,10,10] }});\nconst also = box({{ at: [14,6,0], size: [6,10,10] }});"
        );
        let out = super::render_model_draft(&source, None, Some("plate"))
            .result
            .unwrap();
        assert_eq!(
            out.overlaps
                .iter()
                .map(|b| b.id.as_str())
                .collect::<Vec<_>>(),
            ["near", "also"]
        );
    }

    #[test]
    fn overlap_results_preserve_the_resized_id_and_own_the_right_bodies() {
        let source =
            format!("{OVERLAP_BASE}const neighbor = box({{ at: [12,0,0], size: [6,10,10] }});\n");
        for (result, volume, separate) in [
            ("", 1500., true),
            ("const joined = union(resized, neighbor);", 1800., false),
            (
                "const common = intersect(resized, neighbor, { keepCutter: false });",
                300.,
                false,
            ),
            ("const cut = subtract(resized, neighbor);", 1200., true),
        ] {
            let out = super::render_model(&format!("{source}{result}"), None)
                .result
                .unwrap();
            let plate = &out.bodies.iter().find(|(id, _)| id == "plate").unwrap().1;
            assert!(
                (super::mesh_volume(plate) - volume).abs() < 1e-4,
                "{result}"
            );
            let neighbor = out.bodies.iter().find(|(id, _)| id == "neighbor");
            assert_eq!(neighbor.is_some(), separate);
            if let Some((_, mesh)) = neighbor {
                assert!((super::mesh_volume(mesh) - 600.).abs() < 1e-4);
            }
        }
    }
    use super::*;

    #[test]
    fn renders_an_untitled_buffer_without_a_file() {
        let output = render_buffer("cube([10, 20, 5]);", None).unwrap();
        assert_eq!(output.mesh.triangle_count(), 12);
    }

    #[test]
    fn parameter_overrides_apply_to_the_render_snapshot() {
        let source = "/* [Parameters] */\n// Width in millimeters\nwidth = 10; // [1:1:20]\nshow = true;\n/* [Hidden] */\nheight = 2;\nif (show) cube([width, width, height]);";
        let schema = parameters(source).unwrap();
        assert_eq!(schema.len(), 2);
        assert!(matches!(
            schema[0].control,
            Control::Slider {
                min: 1.0,
                max: 20.0,
                ..
            }
        ));
        assert_eq!(
            schema[0].description.as_deref(),
            Some("Width in millimeters")
        );
        let overrides = [("width".to_owned(), ParamValue::Number(15.0))];
        let adjusted = render_with_parameters(source, None, &overrides).unwrap();
        assert!(
            adjusted
                .mesh
                .positions
                .iter()
                .any(|vertex| vertex[0] == 15.0)
        );
        let hidden = [("show".to_owned(), ParamValue::Bool(false))];
        assert!(
            render_with_parameters(source, None, &hidden)
                .unwrap()
                .mesh
                .is_empty()
        );
        assert!(
            render_buffer(source, None)
                .unwrap()
                .mesh
                .positions
                .iter()
                .any(|vertex| vertex[0] == 10.0)
        );
    }

    #[test]
    fn library_definitions_render_successfully_without_geometry() {
        let output = render_buffer("module part() { cube(10); }", None).unwrap();
        assert!(output.mesh.is_empty());
    }

    #[test]
    fn renders_nested_relative_includes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let main = dir.path().join("model.scad");
        let nested = dir.path().join("nested");
        fs::create_dir(&nested)?;
        fs::write(&main, "include <nested/main.scad>\nmodel();\n")?;
        fs::write(nested.join("main.scad"), "use <shape.scad>\n")?;
        fs::write(
            nested.join("shape.scad"),
            "module model() { cube([11, 12, 13]); }\n",
        )?;
        let tracked = render_tracked(&fs::read_to_string(&main)?, Some(&main), &[]);
        assert_eq!(
            tracked.dependencies,
            BTreeSet::from([
                nested.join("main.scad").canonicalize()?,
                nested.join("shape.scad").canonicalize()?,
            ])
        );
        let output = tracked.result?;
        let bounds: [f32; 3] = std::array::from_fn(|i| {
            output
                .mesh
                .positions
                .iter()
                .map(|p| p[i])
                .fold(0., f32::max)
        });
        assert_eq!(bounds, [11., 12., 13.]);
        let unsaved = "include <nested/main.scad>\nscale([2, 1, 1]) model();\n";
        let edited = render_buffer(unsaved, Some(&main))?;
        assert_eq!(
            edited
                .mesh
                .positions
                .iter()
                .map(|p| p[0])
                .fold(0., f32::max),
            22.
        );
        assert_ne!(fs::read_to_string(&main)?, unsaved);
        Ok(())
    }

    #[test]
    fn tracks_missing_dependencies() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let main = dir.path().join("main.scad");
        let dependency = dir.path().join("missing.scad");
        let output = render_tracked("include <missing.scad>\ncube(1);", Some(&main), &[]);
        assert_eq!(
            output.dependencies,
            BTreeSet::from([dependency_path(&dependency)])
        );
        Ok(())
    }

    #[test]
    fn reports_a_syntax_error_and_can_render_again() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("model.scad");
        fs::write(&path, "// invalid\ncube(;\n")?;
        assert!(
            render_file(&path)
                .err()
                .unwrap()
                .starts_with("Syntax error on line 2:")
        );
        fs::write(&path, "cube(5);\n")?;
        assert!(!render_file(&path)?.mesh.is_empty());
        Ok(())
    }
}
