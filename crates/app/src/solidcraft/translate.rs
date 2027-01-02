//! A deliberately narrow adapter. Anything it cannot represent fails closed.
use std::{collections::BTreeMap, ops::Range};

use scadence_openscad::{
    SketchOutline,
    model::{
        self, BoxFace, Drawing, Geometry, MoveHandle, SolidExtrudeMode, SolidOperation, SplitPlane,
    },
};
use serde_json::{Value, json};

#[path = "translate/profile.rs"]
pub(super) mod profile;

#[derive(Clone, Copy)]
struct Prism {
    corner: [f64; 3],
    size: [f64; 3],
}

impl Prism {
    fn pick(self, faces: &[BoxFace]) -> [f64; 3] {
        let mut pick = std::array::from_fn(|i| self.corner[i] + self.size[i] / 2.);
        for face in faces {
            let (axis, sign) = face.orientation();
            pick[axis] = self.corner[axis] + if sign > 0 { self.size[axis] } else { 0. };
        }
        pick
    }

    fn extrusion(self, face: BoxFace, amount: f64, add: bool) -> Self {
        let (axis, sign) = face.orientation();
        let mut out = self;
        if add {
            if sign < 0 {
                out.corner[axis] -= amount;
            }
            out.size[axis] += amount;
        } else {
            let at = self.corner[axis] + if sign > 0 { self.size[axis] } else { 0. };
            out.corner[axis] = at.min(at + amount * f64::from(sign));
            out.size[axis] = amount.abs();
        }
        out
    }
}

pub(super) fn commands(source: &str, outlines: &[SketchOutline]) -> Result<Vec<Value>, String> {
    commands_for_model(source, &model::read(source)?, outlines, false)
}

pub(super) fn commands_for_model(
    source: &str,
    model: &model::Model,
    outlines: &[SketchOutline],
    strict: bool,
) -> Result<Vec<Value>, String> {
    let mut commands = Vec::new();
    let mut scalars = BTreeMap::new();
    for (name, range) in model.scalar_bindings() {
        let expression = scalar(source, &scalars, range)?;
        let value = snapshot(&expression, &scalars);
        commands.push(command(
            "parameters.add",
            json!({"name":name, "expression":expression}),
        ));
        scalars.insert(name, value);
    }
    let expr = |range| scalar(source, &scalars, range);
    let point = |ranges: &[Range<usize>; 3]| -> Result<_, String> {
        let [x, y, z] = ranges.clone();
        Ok([expr(x)?, expr(y)?, expr(z)?])
    };
    let mut prisms = BTreeMap::<&str, Prism>::new();
    let mut pattern_counts = BTreeMap::<&str, u32>::new();
    for feature in &model.features {
        let name = &feature.binding;
        let body = &feature.body.id;
        let (id, params) = match &feature.geometry {
            Geometry::Box { at, size } => {
                let [x, y, z] = size.clone();
                let corner = at
                    .as_ref()
                    .map(point)
                    .transpose()?
                    .unwrap_or_else(|| [json!(0), json!(0), json!(0)]);
                prisms.insert(
                    name,
                    Prism {
                        corner: corner.clone().map(|v| snapshot(&v, &scalars)),
                        size: point(size)?.map(|v| snapshot(&v, &scalars)),
                    },
                );
                (
                    "solid.box",
                    json!({"corner":corner,"length":expr(x)?,"width":expr(y)?,"height":expr(z)?,"name":name,"body_name":name,"operation":"new"}),
                )
            }
            Geometry::Cylinder { at, radius, height } => (
                "solid.cylinder",
                json!({"base":point(at)?,"radius":expr(radius.clone())?,"height":expr(height.clone())?,"name":name,"body_name":name,"operation":"new"}),
            ),
            Geometry::Extrude {
                sketch,
                distance,
                face,
            } => {
                let sketch = model
                    .sketch(sketch)
                    .ok_or_else(|| format!("{name}: missing sketch"))?;
                let outline = outlines.iter().find(|outline| outline.id == sketch.item.id);
                let plane = if let Some(outline) = outline {
                    outline.plane
                } else if sketch.origin.is_none() && sketch.attachment.is_none() {
                    model::SketchPlane {
                        orientation: sketch.orientation,
                        ..Default::default()
                    }
                } else {
                    return Err(format!("{name}: the sketch plane needs a resolved origin"));
                };
                let distance = expr(distance.clone())?;
                let height = snapshot(&distance, &scalars);
                if height <= 0. {
                    return Err(format!(
                        "{name}: sketch extrusion needs a positive distance"
                    ));
                }
                let single = if face.is_none() {
                    Some(
                        sketch
                            .single_profile()
                            .ok_or_else(|| format!("{name}: select a closed profile"))?,
                    )
                } else {
                    None
                };
                let number = |range| expr(range).map(|value| snapshot(&value, &scalars));
                // Plain rectangles have an exact rectangular prism for later named-face edits.
                if let Some(index) = single.or_else(|| (sketch.drawings.len() == 1).then_some(0))
                    && let Drawing::Rectangle {
                        fields,
                        radius: None,
                        direction,
                    } = &sketch.drawings[index]
                {
                    let [x, y, w, h] = fields.clone();
                    let p = [number(x)?, number(y)?];
                    let q = [
                        p[0] + number(w)? * f64::from(direction[0]),
                        p[1] + number(h)? * f64::from(direction[1]),
                    ];
                    let a = plane.world(p);
                    let b = plane.world(q);
                    let n = plane.normal();
                    let c = std::array::from_fn::<_, 3, _>(|i| b[i] + n[i] * height);
                    let corner = std::array::from_fn(|i| a[i].min(b[i]).min(c[i]));
                    let size = std::array::from_fn(|i| a[i].max(b[i]).max(c[i]) - corner[i]);
                    prisms.insert(name, Prism { corner, size });
                }
                let [u, v, _] = plane.axes();
                commands.push(command(
                    "sketch.create",
                    json!({
                        "plane":{"origin":plane.origin,"x_dir":u,"y_dir":v},
                        "name":format!("{name}_profile")
                    }),
                ));
                profile::drawings(
                    sketch,
                    single,
                    outline.and_then(|outline| outline.topology.as_ref()),
                    expr,
                    number,
                    &mut commands,
                )?;
                commands.push(command("sketch.finish", json!({})));
                let mut params =
                    json!({"distance":distance,"operation":"new","name":name,"body_name":body});
                if let Some((_, boundary)) = face {
                    let profiles: Vec<_> = profile::selected_regions(outlines, sketch, boundary)?
                        .into_iter()
                        .map(|point| json!({"point":point}))
                        .collect();
                    params["profiles"] = json!(profiles);
                }
                ("solid.extrude", params)
            }
            Geometry::SolidExtrude {
                target,
                face,
                distance,
                mode,
                ..
            } => {
                let prism = prisms
                    .get(target.as_str())
                    .copied()
                    .ok_or_else(|| format!("{name}: face extrusion needs a rectangular prism"))?;
                let target_body = &model
                    .by_binding(target)
                    .ok_or_else(|| format!("{name}: missing target {target}"))?
                    .body
                    .id;
                let distance = expr(distance.clone())?;
                let amount = snapshot(&distance, &scalars);
                let add = *mode == SolidExtrudeMode::Add;
                let output = prism.extrusion(*face, amount, add);
                if output.size.iter().any(|side| *side <= 0.) || amount == 0. {
                    return Err(format!("{name}: extrusion collapses the selected body"));
                }
                prisms.insert(name, output);
                let operation = if !add {
                    "new"
                } else if amount < 0. {
                    "cut"
                } else {
                    "join"
                };
                let mut params = json!({"face":prism.pick(&[*face]),"face_body":target_body,"distance":distance,"name":name,"operation":operation});
                if amount < 0. {
                    params["direction"] = json!("negative");
                    params["distance"] = json!(amount.abs());
                }
                if add {
                    params["targets"] = json!([target_body]);
                } else {
                    params["body_name"] = json!(body);
                }
                ("solid.extrude", params)
            }
            Geometry::WallMove {
                target,
                wall,
                distance,
            } => {
                let target = model
                    .by_binding(target)
                    .ok_or_else(|| format!("{name}: missing wall target"))?;
                let wall = scadence_openscad::source_sketch_walls(model, source, target, outlines)?
                    .into_iter()
                    .find(|candidate| candidate.reference == *wall)
                    .ok_or_else(|| {
                        format!("{name}: the saved wall no longer matches a straight sketch prism")
                    })?;
                let center = std::array::from_fn::<_, 3, _>(|i| {
                    (wall.corners[0][i] + wall.corners[2][i]) * 0.5
                });
                (
                    "solid.offset_face",
                    json!({"body":body,"faces":[center],"distance":expr(distance.clone())?,"name":name}),
                )
            }
            Geometry::MoveFace {
                target,
                box_backed: true,
                faces,
                distance,
            } => {
                let axes: Vec<_> = faces
                    .iter()
                    .map(|handle| match handle {
                        MoveHandle::Face(face) => Ok(*face),
                        _ => Err(format!(
                            "{name}: slot faces need a different move operation"
                        )),
                    })
                    .collect::<Result<_, _>>()?;
                let prism = prisms
                    .get(target.as_str())
                    .copied()
                    .ok_or_else(|| format!("{name}: face movement needs a rectangular prism"))?;
                let distance = expr(distance.clone())?;
                let amount = snapshot(&distance, &scalars);
                let result = axes.iter().fold(prism, |current, face| {
                    current.extrusion(*face, amount, true)
                });
                if amount == 0. || result.size.iter().any(|side| *side <= 0.) {
                    return Err(format!("{name}: moving these faces collapses the body"));
                }
                prisms.insert(name, result);
                if let [face] = axes.as_slice() {
                    (
                        "solid.press_pull",
                        json!({"face":prism.pick(&[*face]),"body":body,"distance":distance}),
                    )
                } else {
                    let points: Vec<_> = axes.iter().map(|face| prism.pick(&[*face])).collect();
                    (
                        "solid.offset_face",
                        json!({"faces":points,"body":body,"distance":distance,"name":name}),
                    )
                }
            }
            Geometry::MoveFace { .. } if strict => {
                commands.extend(replay_move(model, source, feature)?);
                continue;
            }
            Geometry::Pattern { seed, axes } => {
                let mut total_count = pattern_counts.get(seed.as_str()).copied().unwrap_or(1);
                let seed = &model
                    .by_binding(seed)
                    .ok_or_else(|| format!("{name}: missing pattern seed {seed}"))?
                    .body
                    .id;
                commands.push(copy_body(seed, body));
                for (i, axis) in axes.iter().enumerate() {
                    let Some(axis) = axis else { continue };
                    let count = snapshot(&expr(axis.count.clone())?, &scalars);
                    if count.fract() != 0. || !(1. ..=4096.).contains(&count) {
                        return Err(format!(
                            "{name}: pattern count must be an integer from 1 to 4096"
                        ));
                    }
                    let count = count as u32;
                    total_count = total_count
                        .checked_mul(count)
                        .filter(|total| *total <= 4096)
                        .ok_or_else(|| {
                            format!("{name}: pattern exceeds the 4096 instance limit")
                        })?;
                    if count == 1 {
                        continue;
                    }
                    let distance = expr(axis.distance.clone())?;
                    let amount = snapshot(&distance, &scalars);
                    if amount == 0. {
                        return Err(format!("{name}: unsupported pattern spacing"));
                    }
                    let mut direction = [0; 3];
                    direction[i] = if amount < 0. { -1 } else { 1 };
                    let distance = if amount < 0. {
                        json!(amount.abs())
                    } else {
                        distance
                    };
                    let copy_step = format!("Scadence copies of {name}, axis {i}");
                    let mut params = json!({"bodies":[body],"dir1":direction,"count1":count,"name":copy_step,"join":false});
                    if axis.total {
                        params["distance1"] = json!("count_extent");
                        params["extent1"] = distance;
                    } else {
                        params["spacing1"] = distance;
                    }
                    commands.push(command("solid.pattern.rectangular", params));
                    commands.push(command("solid.combine", json!({"target":body,"tool_features":[copy_step],"operation":"join","touching":"one_body"})));
                }
                pattern_counts.insert(name, total_count);
                continue;
            }
            Geometry::Split {
                target,
                plane,
                positive,
            } => {
                let target_body = &model
                    .by_binding(target)
                    .ok_or_else(|| format!("{name}: missing split target {target}"))?
                    .body
                    .id;
                if !positive {
                    // Each non-retained output needs its own untouched target before either trim runs.
                    for piece in model.features.iter().filter(|other| {
                        other.declaration == feature.declaration && &other.body.id != target_body
                    }) {
                        commands.push(copy_body(target_body, &piece.body.id));
                    }
                }
                let plane = match plane {
                    SplitPlane::World {
                        point: origin,
                        normal,
                    } => {
                        let origin = point(origin)?;
                        let normal = point(normal)?.map(|v| v.as_f64()).into_iter().collect::<Option<Vec<_>>>()
                            .ok_or_else(|| format!("{name}: the preview adapter only supports literal split normals"))?;
                        json!({"origin":origin,"normal":normal})
                    }
                    SplitPlane::Face { binding, face } => {
                        let Some(Geometry::Box { at, size }) =
                            model.by_binding(binding).map(|feature| &feature.geometry)
                        else {
                            return Err(format!(
                                "{name}: the cutting face must be directly on a box"
                            ));
                        };
                        let (axis, sign) = face.orientation();
                        let offset = at
                            .as_ref()
                            .map(|p| expr(p[axis].clone()))
                            .transpose()?
                            .unwrap_or(json!(0.));
                        let mut origin = [json!(0.), json!(0.), json!(0.)];
                        origin[axis] = if sign < 0 {
                            offset
                        } else {
                            let size = expr(size[axis].clone())?;
                            json!(format!(
                                "{} + {}",
                                length_expression(&offset),
                                length_expression(&size)
                            ))
                        };
                        json!({"origin":origin,"normal":face.normal()})
                    }
                };
                (
                    "solid.split_body",
                    json!({"body":body,"trim_planes":[plane],"trim_piece":{"sides":[positive]},"name":name}),
                )
            }
            Geometry::Boolean {
                op,
                target,
                cutter,
                removed,
            } => {
                let target_body = &model
                    .by_binding(target)
                    .ok_or_else(|| format!("{name}: missing target {target}"))?
                    .body
                    .id;
                let cutter_body = &model
                    .by_binding(cutter)
                    .ok_or_else(|| format!("{name}: missing cutter {cutter}"))?
                    .body
                    .id;
                if !removed
                    && let Some(sibling) = model.features.iter().find(|other| {
                        other.declaration == feature.declaration
                            && matches!(other.geometry, Geometry::Boolean { removed: true, .. })
                    })
                {
                    // Preserve the uncut target long enough to make the complementary output.
                    commands.push(copy_body(target_body, &sibling.body.id));
                }
                let operation = match (op, removed) {
                    (SolidOperation::Subtract, false) | (SolidOperation::Intersect, true) => "cut",
                    (SolidOperation::Intersect, false) | (SolidOperation::Subtract, true) => {
                        "intersect"
                    }
                    (SolidOperation::Union, _) => "join",
                };
                // The native body list controls what gets published, including hidden/consumed tools.
                let command = if strict && *removed {
                    "scadence.optional_boolean"
                } else {
                    "solid.combine"
                };
                (
                    command,
                    json!({"target":body,"tools":[cutter_body],"operation":operation,"keep_tools":true,"name":name}),
                )
            }
            Geometry::RimTreatment {
                kind,
                amount,
                planar,
                openings,
                ..
            } if openings.is_empty() => {
                if model.treatment_suppression(name) == Some(true) {
                    continue;
                }
                let rim = planar.unwrap_or(model::PlanarRim {
                    face: BoxFace::Top,
                    inner: false,
                });
                (
                    "scadence.planar_rim",
                    json!({
                        "kind":kind.call(),"body":body,"name":name,"face":rim.face.name(),"inner":rim.inner,"amount":expr(amount.clone())?
                    }),
                )
            }
            Geometry::RimTreatment {
                kind,
                target,
                amount,
                openings,
                planar: None,
            } if !openings.is_empty() => {
                if model.treatment_suppression(name) == Some(true) {
                    continue;
                }
                let target = model
                    .by_binding(target)
                    .ok_or_else(|| format!("{name}: missing rim target"))?;
                let available =
                    scadence_openscad::source_slot_rims(model, source, target, outlines)?;
                let profiles = openings
                    .iter()
                    .map(|reference| {
                        let mut rim = available
                            .iter()
                            .find(|rim| rim.reference.origin == reference.origin)
                            .cloned()
                            .ok_or_else(|| {
                                format!(
                                    "{name}: {} no longer matches an opening",
                                    reference.source()
                                )
                            })?;
                        rim.reference.end = reference.end;
                        Ok(rim)
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                (
                    "scadence.slot_rims",
                    json!({"kind":kind.call(),"body":body,"name":name,"profiles":profiles,"amount":expr(amount.clone())?}),
                )
            }
            Geometry::SeamTreatment {
                kind,
                target,
                references,
                amount,
            } => {
                if model.treatment_suppression(name) == Some(true) {
                    continue;
                }
                let target = model
                    .by_binding(target)
                    .ok_or_else(|| format!("{name}: missing seam target"))?;
                let available =
                    scadence_openscad::source_straight_seams(model, source, target, outlines)?;
                let seams = references
                    .iter()
                    .map(|reference| {
                        available
                            .iter()
                            .find(|seam| &seam.reference == reference)
                            .ok_or_else(|| {
                                format!("{name}: {} no longer matches a seam", reference.source())
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                (
                    "scadence.straight_seams",
                    json!({"kind":kind.call(),"body":body,"name":name,"seams":seams,"amount":expr(amount.clone())?}),
                )
            }
            Geometry::EdgeTreatment {
                kind,
                target,
                edges,
                amount,
            } => {
                if model.treatment_suppression(name) == Some(true) {
                    continue;
                }
                let Some(Geometry::Box { at, size }) =
                    model.by_binding(target).map(|feature| &feature.geometry)
                else {
                    return Err(format!(
                        "{name}: only edge treatments directly on a box are supported"
                    ));
                };
                let corner = at
                    .as_ref()
                    .map(point)
                    .transpose()?
                    .map_or([0.; 3], |p| p.map(|v| snapshot(&v, &scalars)));
                let size = point(size)?.map(|v| snapshot(&v, &scalars));
                let amount = expr(amount.clone())?;
                if !edges
                    .iter()
                    .all(|edge| edge.fits(snapshot(&amount, &scalars), size))
                {
                    return Err(format!("{} {name}: {}", kind.label(), kind.limit_message()));
                }
                let picks: Vec<_> = edges
                    .iter()
                    .map(|edge| {
                        let mut pick: [f64; 3] = std::array::from_fn(|i| corner[i] + size[i] / 2.);
                        for face in edge.faces() {
                            let (axis, sign) = face.orientation();
                            pick[axis] = corner[axis] + if sign > 0 { size[axis] } else { 0. };
                        }
                        pick
                    })
                    .collect();
                let mut params =
                    json!({"body":target,"edges":picks,"tangent_chain":false,"name":name});
                params[kind.field_key()] = amount;
                (
                    if kind.call() == "fillet" {
                        "solid.fillet"
                    } else {
                        "solid.chamfer"
                    },
                    params,
                )
            }
            Geometry::Imported(_) if strict => continue,
            _ => {
                return Err(format!(
                    "{name}: unsupported operation {}",
                    feature.operation()
                ));
            }
        };
        commands.push(command(id, params));
    }
    Ok(commands)
}

fn replay_move(
    model: &model::Model,
    source: &str,
    feature: &model::Feature,
) -> Result<Vec<Value>, String> {
    let (source, output) = scadence_openscad::source_move_replay(model, source, feature)?;
    let replay = model::read(&source)?;
    let evaluate = scadence_openscad::source_scalar_evaluator(&replay, &source)?;
    let outlines = scadence_openscad::source_sketches(&replay, &source, evaluate)?.outline;
    let output = &replay
        .by_binding(&output)
        .ok_or("Missing Move Face replay output")?
        .body
        .id;
    // The replay contains one reconstructed body and shares the original parameter names.
    let temporary = |name: &str| format!("Scadence replay {} {name}", feature.binding);
    let body = &feature.body.id;
    let mut rebuilt = commands_for_model(&source, &replay, &outlines, false)?;
    rebuilt.retain(|step| step["command"] != "parameters.add");
    for step in &mut rebuilt {
        if model
            .feature(body)
            .is_some_and(|current| current.binding == feature.binding)
            && let Some(finish) = step["params"]["name"]
                .as_str()
                .and_then(|name| replay.by_binding(name))
            && matches!(
                finish.geometry,
                Geometry::EdgeTreatment { .. }
                    | Geometry::SeamTreatment { .. }
                    | Geometry::RimTreatment { .. }
            )
        {
            let mut capture = treatment_capture(finish, &temporary(output));
            capture["published_body"] = json!(body);
            step["replayed_treatment"] = capture;
        }
        let params = &mut step["params"];
        for key in ["body", "body_name", "name"] {
            if let Some(name) = params[key].as_str() {
                params[key] = json!(temporary(name));
            }
        }
    }
    rebuilt.push(command("solid.remove", json!({"bodies":[body]})));
    rebuilt.push(command(
        "body.rename",
        json!({"body":temporary(output),"name":body}),
    ));
    Ok(rebuilt)
}

pub(super) fn treatment_capture(feature: &model::Feature, body: &str) -> Value {
    let (rim, slot) = match &feature.geometry {
        Geometry::RimTreatment { openings, .. } => (
            true,
            if let [opening] = openings.as_slice() {
                opening.sketch_drawing()
            } else {
                None
            },
        ),
        _ => (false, None),
    };
    json!({"body":body,"binding":feature.binding,"rim":rim,"slot_drawing":slot})
}

fn scalar(
    source: &str,
    scalars: &BTreeMap<&str, f64>,
    range: Range<usize>,
) -> Result<Value, String> {
    let expression = source[range].trim();
    if let Ok(value) = expression.parse::<f64>()
        && value.is_finite()
    {
        return Ok(json!(value));
    }
    if scalars.contains_key(expression) {
        return Ok(json!(expression));
    }
    scadence_openscad::source_number(expression, |name| scalars.get(name).copied())
        .map(|value| json!(value))
        .ok_or_else(|| format!("unsupported scalar expression: {expression}"))
}

fn snapshot(value: &Value, scalars: &BTreeMap<&str, f64>) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| scalars[value.as_str().unwrap()])
}

fn length_expression(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| format!("{value} mm"), str::to_owned)
}

fn copy_body(from: &str, to: &str) -> Value {
    command(
        "solid.move",
        json!({"bodies":[from],"copy":true,"translate":[0,0,0],"body_name":to}),
    )
}

fn command(id: &str, params: Value) -> Value {
    json!({"command":id,"params":params})
}
