use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotSide {
    Start,
    End,
    Left,
    Right,
}

impl SlotSide {
    pub const ALL: [Self; 4] = [Self::Start, Self::End, Self::Left, Self::Right];

    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MoveHandle {
    Face(BoxFace),
    Slot { drawing: String, side: SlotSide },
}

impl MoveHandle {
    pub fn source(&self) -> String {
        match self {
            Self::Face(face) => format!("{:?}", face.name()),
            Self::Slot { drawing, side } => {
                format!("{{ slot: {drawing:?}, side: {:?} }}", side.name())
            }
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Face(face) => face.name().into(),
            Self::Slot { drawing, side } => format!("{drawing} · {}", side.name()),
        }
    }
}

pub(super) fn read(
    model: &mut Model,
    binding: &str,
    rhs: Tokens<'_>,
    variables: &BTreeSet<&str>,
    declaration: Range<usize>,
) -> Result<(), String> {
    let args = rhs.slice(1..rhs.len()).list("(", ")")?;
    let [target, options] = args.as_slice() else {
        return Err("Expected moveFace(body, { faces: [...], distance })".into());
    };
    let target = target
        .ident(0)
        .filter(|_| target.len() == 1)
        .ok_or("Move Face needs a body binding")?;
    let input = model
        .by_binding(target)
        .filter(|feature| model.is_current(feature))
        .ok_or("Move Face needs a current body")?;
    let options = options.options()?;
    if options.len() != 2 || !options.contains_key("faces") || !options.contains_key("distance") {
        return Err("Expected moveFace(body, { faces: [...], distance })".into());
    }
    let amount = options["distance"];
    amount.validate(variables)?;
    let handles = options["faces"].list("[", "]")?;
    if handles.is_empty() || handles.len() > 16 {
        return Err("Select 1–16 compatible move handles".into());
    }
    let string = |token: Tokens<'_>| serde_json::from_str::<String>(token.text()).ok();
    let mut faces = Vec::new();
    for handle in handles {
        let selector = if let Some(name) = string(handle) {
            MoveHandle::Face(BoxFace::from_name(&name).ok_or("Unknown Move Face side")?)
        } else {
            let fields = handle.options()?;
            if fields.len() != 2 {
                return Err("Expected { slot: drawing, side: side }".into());
            }
            let drawing = fields
                .get("slot")
                .and_then(|token| string(*token))
                .ok_or("Move Face needs a named slot")?;
            let side = fields
                .get("side")
                .and_then(|token| string(*token))
                .and_then(|name| SlotSide::ALL.into_iter().find(|side| side.name() == name))
                .ok_or("Unknown slot side")?;
            MoveHandle::Slot { drawing, side }
        };
        if faces.contains(&selector) {
            return Err("A Move Face handle is selected twice".into());
        }
        faces.push(selector);
    }
    let body = input.body.clone();
    let box_backed = input.has_box_faces();
    model.consumed.insert(target.into());
    model.features.push(Feature {
        body,
        binding: binding.into(),
        declaration,
        geometry: Geometry::MoveFace {
            target: target.into(),
            box_backed,
            faces,
            distance: amount.span(),
        },
    });
    Ok(())
}

/// Analytic metadata for picking the walls of a keyed slot, independent of tessellation IDs.
#[derive(Clone, Debug)]
pub struct MoveSlot {
    pub drawing: String,
    pub inner: bool,
    pub plane: SketchPlane,
    pub center: [f64; 2],
    pub axis: [f64; 2],
    pub radius: f64,
    pub half: f64,
}

pub(crate) fn slots(
    model: &Model,
    source: &str,
    feature: &Feature,
    outlines: &[crate::SketchOutline],
    evaluate: impl Fn(&[&str]) -> Result<Vec<f64>, String>,
) -> Vec<MoveSlot> {
    let Some(base) = feature.move_face_base(model) else {
        return Vec::new();
    };
    let Geometry::Extrude {
        sketch,
        face: selected,
        ..
    } = &base.geometry
    else {
        return Vec::new();
    };
    let Some(sketch) = model.sketch(sketch) else {
        return Vec::new();
    };
    let Some(outline) = outlines.iter().find(|outline| outline.id == sketch.item.id) else {
        return Vec::new();
    };
    let rings = selected.as_ref().and_then(|(_, boundary)| {
        let paths = outline.topology.as_ref()?.resolve(boundary).ok()?;
        let outer = (0..paths.len())
            .max_by(|&a, &b| area(&paths[a]).abs().total_cmp(&area(&paths[b]).abs()))?;
        Some((boundary, outer))
    });
    sketch
        .keys
        .iter()
        .zip(&sketch.drawings)
        .enumerate()
        .filter_map(|(i, (key, drawing))| {
            let Drawing::Slot { fields } = drawing else {
                return None;
            };
            let inner = if let Some((boundary, outer)) = rings {
                let ring = boundary.iter().position(|ring| {
                    ring.iter()
                        .all(|edge| edge[0].split('.').next() == Some(key))
                })?;
                ring != outer
            } else {
                if selected.is_some() || sketch.single_profile() != Some(i) {
                    return None;
                }
                false
            };
            let [x, y, width, length, angle] = values(source, fields, &evaluate).ok()?;
            let (sin, cos) = angle.to_radians().sin_cos();
            Some(MoveSlot {
                drawing: key.clone(),
                inner,
                plane: outline.plane,
                center: [x, y],
                axis: [cos, sin],
                radius: width * 0.5,
                half: (length - width) * 0.5,
            })
        })
        .collect()
}

pub(crate) struct Replay {
    pub source: String,
    pub output: String,
}

#[derive(Default)]
struct Resize {
    faces: [[f64; 2]; 3],
    slots: BTreeMap<String, [f64; 4]>,
}

type Evaluate<'a> = dyn Fn(&[&str]) -> Result<Vec<f64>, String> + 'a;

/// The replay is transient: its original binding names let existing finish resolution
/// follow named edges and drawings without modifying any authored declaration.
pub(crate) fn replay(
    model: &Model,
    source: &str,
    step: &Feature,
    evaluate: impl Fn(&[&str]) -> Result<Vec<f64>, String>,
) -> Result<Replay, String> {
    let mut resize = Resize::default();
    let mut chain = Vec::new();
    let mut cursor = step;
    let mut saw_finish = false;
    loop {
        let target = match &cursor.geometry {
            Geometry::MoveFace {
                target,
                faces,
                distance,
                ..
            } if !saw_finish => {
                let d = evaluate(&[&source[distance.clone()]])?[0];
                if !d.is_finite() || d == 0. {
                    return Err("Move Face needs a nonzero finite distance".into());
                }
                for face in faces {
                    match face {
                        MoveHandle::Face(face) => {
                            let (axis, sign) = face.orientation();
                            resize.faces[axis][usize::from(sign > 0)] += d;
                        }
                        MoveHandle::Slot { drawing, side } => {
                            resize.slots.entry(drawing.clone()).or_default()[*side as usize] += d
                        }
                    }
                }
                target
            }
            Geometry::SolidExtrude {
                target,
                face,
                sketch_backed: false,
                distance,
                mode: SolidExtrudeMode::Add,
            } if !saw_finish => {
                let (axis, sign) = face.orientation();
                resize.faces[axis][usize::from(sign > 0)] +=
                    evaluate(&[&source[distance.clone()]])?[0];
                target
            }
            Geometry::EdgeTreatment { target, .. }
            | Geometry::SeamTreatment { target, .. }
            | Geometry::RimTreatment { target, .. } => {
                saw_finish = true;
                chain.push(cursor);
                target
            }
            Geometry::Box { .. } | Geometry::Extrude { .. } => break,
            _ => return Err("Move Face cannot replay this body's construction history".into()),
        };
        cursor = model
            .by_binding(target)
            .ok_or("The Move Face base is missing")?;
    }
    let output = chain.first().unwrap_or(&cursor).binding.clone();
    let mut program = format!("{HEADER}\n");
    use std::fmt::Write as _;
    for (name, span) in &model.parameters {
        writeln!(program, "const {name} = {};", &source[span.clone()]).unwrap();
    }
    let name = &cursor.binding;
    match &cursor.geometry {
        Geometry::Box { at, size } => {
            if !resize.slots.is_empty() {
                return Err("This box has no named slot to move".into());
            }
            let mut at = at
                .as_ref()
                .map(|at| values(source, at, &evaluate))
                .transpose()?
                .unwrap_or([0.; 3]);
            let mut size = values(source, size, &evaluate)?;
            for i in 0..3 {
                let [lo, hi] = resize.faces[i];
                at[i] -= lo;
                size[i] += lo + hi;
                if size[i] <= 0. || !size[i].is_finite() {
                    return Err("Move Face would collapse the box".into());
                }
            }
            writeln!(
                program,
                "const {name} = box({{ at: {at:?}, size: {size:?} }});"
            )
            .unwrap();
        }
        Geometry::Extrude {
            sketch,
            distance,
            face,
        } => {
            let sketch = model
                .sketch(sketch)
                .ok_or("The Move Face sketch is missing")?;
            if sketch.attachment.is_some() {
                return Err("Move Face needs a standalone sketch profile for this body".into());
            }
            let mut height = evaluate(&[&source[distance.clone()]])?[0];
            let (drawing_code, origin, cap_delta) = resize_sketch(
                sketch,
                source,
                face.as_ref().map(|(_, path)| path),
                &resize,
                &evaluate,
            )?;
            height += cap_delta;
            if !height.is_finite() || height <= 0. {
                return Err("Move Face would leave no extrusion thickness".into());
            }
            let sketch_name = &sketch.item.id;
            let directions = sketch.orientation.directions();
            writeln!(program, "const {sketch_name} = sketch({{plane: plane({{origin: {origin:?}, directions: {directions}}}), drawings: {drawing_code}}});").unwrap();
            let selection = face.as_ref().map_or_else(
                || sketch_name.clone(),
                |(_, path)| face::selection_source(sketch_name, path),
            );
            writeln!(
                program,
                "const {name} = extrude({selection}, {{ distance: {height} }});"
            )
            .unwrap();
        }
        _ => unreachable!(),
    }
    for finish in chain.into_iter().rev() {
        writeln!(
            program,
            "{};",
            source[finish.declaration.clone()].trim_end_matches(';')
        )
        .unwrap();
    }
    Ok(Replay {
        source: program,
        output,
    })
}

fn values<const N: usize>(
    source: &str,
    spans: &[Range<usize>; N],
    eval: &Evaluate<'_>,
) -> Result<[f64; N], String> {
    let input = spans.each_ref().map(|span| &source[span.clone()]);
    eval(&input)?
        .try_into()
        .map_err(|_| "Invalid Move Face dimensions".into())
}

fn resize_sketch(
    sketch: &Sketch,
    source: &str,
    boundary: Option<&face::Boundary>,
    resize: &Resize,
    evaluate: &Evaluate<'_>,
) -> Result<(String, [f64; 3], f64), String> {
    let mut origin = sketch
        .origin
        .as_ref()
        .map(|spans| values(source, spans, evaluate))
        .transpose()?
        .unwrap_or([0.; 3]);
    let [u, v, n] = sketch.orientation.axes();
    let side = |vector: [f64; 3]| {
        let i = vector.iter().position(|v| *v != 0.).unwrap();
        let [lo, hi] = resize.faces[i];
        if vector[i] > 0. { [lo, hi] } else { [hi, lo] }
    };
    let local = [side(u), side(v)];
    let [back, front] = side(n);
    for i in 0..3 {
        origin[i] -= back * n[i];
    }
    let evaluated = face::geometry(sketch, source, evaluate)?;
    let (outer, paths, active_keys) = if let Some(boundary) = boundary {
        let paths = evaluated.topology?.resolve(boundary)?;
        if !face::one_connected_profile(&paths) {
            return Err("Move Face needs one connected sketch profile".into());
        }
        let outer = (0..paths.len())
            .max_by(|&a, &b| area(&paths[a]).abs().total_cmp(&area(&paths[b]).abs()))
            .ok_or("Empty Move Face profile")?;
        let keys = |ring: &Vec<wall::WallRef>| {
            ring.iter()
                .filter_map(|edge| edge[0].split('.').next())
                .map(str::to_owned)
                .collect::<BTreeSet<_>>()
        };
        let keys: Vec<_> = boundary.iter().map(keys).collect();
        (outer, paths, keys)
    } else {
        let index = sketch
            .single_profile()
            .ok_or("Move Face needs one closed sketch outline")?;
        (
            0,
            vec![evaluated.outlines[index].1.clone()],
            vec![BTreeSet::from([sketch.keys[index].clone()])],
        )
    };
    let [lo, hi] = limits(&paths[outer]);
    let contains_opening = |[a, b]: [[f64; 2]; 2]| {
        (0..2).all(|i| a[i] > lo[i] - local[i][0] + 1e-6 && b[i] < hi[i] + local[i][1] - 1e-6)
    };
    let mut updates = Vec::new();
    let moved_outer = local.iter().flatten().any(|d| *d != 0.);
    if moved_outer
        && paths.iter().enumerate().any(|(i, path)| {
            i != outer
                && !active_keys[i]
                    .iter()
                    .any(|key| resize.slots.contains_key(key))
                && !contains_opening(limits(path))
        })
    {
        return Err("Move Face would run an outer wall into a through-opening".into());
    }
    if moved_outer {
        let keys = &active_keys[outer];
        let rectangular = face::rectangle_bounds(&paths[outer], [0.; 2]).is_some();
        for (key, drawing) in sketch
            .keys
            .iter()
            .zip(&sketch.drawings)
            .filter(|(key, _)| keys.contains(*key))
        {
            match drawing {
                Drawing::Rectangle { fields, radius, .. } if keys.len() == 1 => {
                    let [x, y, w, h] = values(source, fields, evaluate)?;
                    let mut at = [x, y];
                    let mut size = [w, h];
                    for i in 0..2 {
                        let [lo, hi] = local[i];
                        at[i] += if size[i] > 0. { -lo } else { hi };
                        size[i] += size[i].signum() * (lo + hi);
                        if size[i].signum() != [w, h][i].signum() {
                            return Err("Move Face would reverse a rectangle extent".into());
                        }
                    }
                    let radius = radius
                        .as_ref()
                        .map(|span| evaluate(&[&source[span.clone()]]).map(|v| v[0]))
                        .transpose()?
                        .unwrap_or(0.);
                    if size.iter().any(|s| s.abs() <= 0. || s.abs() < radius * 2.) {
                        return Err("The resized rectangle cannot retain its corner radius".into());
                    }
                    set(&mut updates, fields, [at[0], at[1], size[0], size[1]]);
                }
                Drawing::Line {
                    ends,
                    construction: false,
                    ..
                } if rectangular && keys.len() == 4 => {
                    for end in ends {
                        let LineEnd::Point(fields) = end else {
                            if matches!(end, LineEnd::OnEdge { .. }) {
                                continue;
                            }
                            return Err(
                                "The rectangle corners need points or linked endpoints".into()
                            );
                        };
                        let mut p = values(source, fields, evaluate)?;
                        for i in 0..2 {
                            p[i] += if (p[i] - lo[i]).abs() < 1e-6 {
                                -local[i][0]
                            } else if (p[i] - hi[i]).abs() < 1e-6 {
                                local[i][1]
                            } else {
                                return Err(format!(
                                    "The {key} endpoint does not match a rectangle corner"
                                ));
                            };
                            if hi[i] - lo[i] + local[i][0] + local[i][1] <= 1e-6 {
                                return Err("Move Face would collapse the outline".into());
                            }
                        }
                        set(&mut updates, fields, p);
                    }
                }
                _ => {
                    return Err(
                        "Move Face needs a rectangular outline or a named slot handle".into(),
                    );
                }
            }
        }
    }
    for (key, delta) in &resize.slots {
        let i = sketch
            .keys
            .iter()
            .position(|k| k == key)
            .ok_or_else(|| format!("The slot {key} no longer exists"))?;
        let Drawing::Slot { fields } = &sketch.drawings[i] else {
            return Err(format!("{key} no longer names a slot"));
        };
        let ring = active_keys
            .iter()
            .position(|keys| keys.len() == 1 && keys.contains(key))
            .ok_or_else(|| format!("{key} no longer matches a complete slot boundary"))?;
        let sign = if ring == outer { 1. } else { -1. };
        let [start, end, left, right] = delta.map(|d| sign * d);
        let [x, y, width, length, angle] = values(source, fields, evaluate)?;
        let width = width + left + right;
        let length = length + start + end;
        if width <= 1e-6 || length <= width + 1e-6 || !length.is_finite() {
            return Err("The move would close the slot or collapse its straight walls".into());
        }
        let (s, c) = angle.to_radians().sin_cos();
        let a = 0.5 * (end - start);
        let b = 0.5 * (left - right);
        let center = [x + a * c - b * s, y + a * s + b * c];
        if ring != outer {
            let extent = [c, s].map(|n| n.abs() * (length - width) * 0.5 + width * 0.5);
            let bounds = [
                std::array::from_fn(|i| center[i] - extent[i]),
                std::array::from_fn(|i| center[i] + extent[i]),
            ];
            if !contains_opening(bounds) {
                return Err("The moved slot would cross the outside wall".into());
            }
        }
        set(
            &mut updates,
            fields,
            [center[0], center[1], width, length, angle],
        );
    }
    let (span, keyed) = sketch
        .container
        .clone()
        .unwrap_or_else(|| (sketch.drawing_spans[0].clone(), false));
    let raw = changed(source, span, updates);
    let code = if sketch.container.is_some() || keyed {
        raw
    } else {
        format!("[{raw}]")
    };
    Ok((code, origin, back + front))
}

fn area(path: &[[f64; 2]]) -> f64 {
    path.iter()
        .zip(path.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum()
}

fn limits(path: &[[f64; 2]]) -> [[f64; 2]; 2] {
    path.iter().fold(
        [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]],
        |[lo, hi], p| {
            [
                std::array::from_fn(|i| lo[i].min(p[i])),
                std::array::from_fn(|i| hi[i].max(p[i])),
            ]
        },
    )
}

fn set<const N: usize>(
    updates: &mut Vec<(Range<usize>, f64)>,
    fields: &[Range<usize>; N],
    values: [f64; N],
) {
    updates.extend(fields.iter().cloned().zip(values));
}

fn changed(source: &str, span: Range<usize>, mut updates: Vec<(Range<usize>, f64)>) -> String {
    let mut result = source[span.clone()].to_owned();
    updates.sort_unstable_by_key(|(field, _)| std::cmp::Reverse(field.start));
    updates.dedup_by_key(|(field, _)| field.start);
    for (field, value) in updates {
        result.replace_range(
            field.start - span.start..field.end - span.start,
            &value.to_string(),
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_moves_keep_the_body_identity_and_legacy_extrude() {
        let source = r#"// scadence-model:1
const blank = box({ size: [20,10,5] });
const scale = 2;
const pulled = moveFace(blank, { faces: ["right", "left", "top"], distance: scale });
view({ items: { blank: { name: "Fixture" } } });
"#;
        let model = super::super::read(source).unwrap();
        let body = model.feature("blank").unwrap();
        assert_eq!(
            (body.binding.as_str(), body.body.name.as_str()),
            ("pulled", "Fixture")
        );
        let Geometry::MoveFace { distance, .. } = &body.geometry else {
            panic!("expected Move Face");
        };
        assert_eq!(&source[distance.clone()], "scale");
        let moved = crate::render_model(source, None).result.unwrap();
        assert!(moved.step_issues.is_empty(), "{:?}", moved.step_issues);
        assert_eq!(
            crate::mesh_bounds(&moved.bodies[0].1),
            ([-2., 0., 0.], [22., 10., 7.])
        );
        let resized = crate::render_model(&source.replace("scale = 2", "scale = 3"), None)
            .result
            .unwrap();
        assert_eq!(
            crate::mesh_bounds(&resized.bodies[0].1),
            ([-3., 0., 0.], [23., 10., 8.])
        );
        let old = "// scadence-model:1\nconst blank = box({ size: [20,10,5] });\nconst raised = extrude(blank.face(\"top\"), { distance: 2 });";
        let legacy = crate::render_model(old, None).result.unwrap();
        assert_eq!(
            crate::mesh_bounds(&legacy.bodies[0].1),
            ([0., 0., 0.], [20., 10., 7.])
        );
        let collapsed = crate::render_model(&source.replace("scale = 2", "scale = -11"), None)
            .result
            .unwrap();
        assert!(collapsed.step_issues["pulled"].message.contains("collapse"));
    }

    #[test]
    fn move_face_attachments_follow_the_new_plane_without_retargeting_history() {
        let source = r#"// scadence-model:1
const blank = box({ size: [20,10,5] });
const historical = sketch({ plane: blank.face("top"), drawings: [rectangle({ at: [1,1], size: [3,2] })] });
const moved = moveFace(blank, { faces: ["top"], distance: 2 });
const carried = sketch({ plane: moved.face("top"), drawings: [rectangle({ at: [1,1], size: [3,2] })] });
"#;
        let rendered = crate::render_model(source, None).result.unwrap();
        let [before, after] = rendered.outline.as_slice() else {
            panic!("expected two sketches")
        };
        assert_eq!(before.plane.origin[2], 5.);
        assert_eq!(after.plane.origin[2], 7.);
        assert_eq!(
            before.contours[0]
                .iter()
                .map(|p| [p[0], p[1]])
                .collect::<Vec<_>>(),
            after.contours[0]
                .iter()
                .map(|p| [p[0], p[1]])
                .collect::<Vec<_>>()
        );
        let forward = r#"// scadence-model:1
const blank = box({ size: [20,10,5] });
const carried = sketch({ plane: moved.face("top"), drawings: [rectangle({ at: [1,1], size: [3,2] })] });
const moved = moveFace(blank, { faces: ["top"], distance: 2 });
"#;
        assert!(
            super::super::read(forward)
                .unwrap_err()
                .contains("earlier box step")
        );
    }

    #[test]
    fn moves_the_extents_of_a_rounded_rectangle_and_a_raised_slot() {
        let model = r#"// scadence-model:1
const outline = sketch({ drawings: { plate: rectangle({ at: [0,0], size: [20,10], cornerRadius: 2 }) } });
const blank = extrude(outline, { distance: 5 });
const pulled = moveFace(blank, { faces: ["right", "bottom"], distance: 3 });
"#;
        let moved = crate::render_model(model, None).result.unwrap();
        assert!(moved.step_issues.is_empty(), "{:?}", moved.step_issues);
        assert_eq!(
            crate::mesh_bounds(&moved.bodies[0].1),
            ([0., 0., -3.], [23., 10., 5.])
        );
        let slot = r#"// scadence-model:1
const outline = sketch({ drawings: { slot_1: slot({ at: [10,5], width: 4, length: 10, angle: 0 }) } });
const blank = extrude(outline, { distance: 5 });
const pulled = moveFace(blank, { faces: [{ slot: "slot_1", side: "end" }], distance: 3 });
"#;
        let moved = crate::render_model(slot, None).result.unwrap();
        assert!(moved.step_issues.is_empty(), "{:?}", moved.step_issues);
        assert_eq!(
            crate::mesh_bounds(&moved.bodies[0].1),
            ([5., 3., 0.], [18., 7., 5.])
        );
    }
}
