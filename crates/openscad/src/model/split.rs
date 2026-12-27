use super::*;

#[derive(Clone, Debug)]
pub enum SplitPlane {
    World {
        point: [Range<usize>; 3],
        normal: [Range<usize>; 3],
    },
    Face {
        binding: String,
        face: BoxFace,
    },
}

pub(super) fn read_split(
    model: &mut Model,
    variables: &BTreeSet<&str>,
    rhs: Tokens<'_>,
    bindings: [&str; 2],
    declaration: Range<usize>,
) -> Result<(), String> {
    let form = "Expected const { negative, positive } = split(body, plane, options)";
    let args = rhs.slice(1..rhs.len()).list("(", ")")?;
    let [target_arg, plane_arg, rest @ ..] = args.as_slice() else {
        return Err(form.into());
    };
    let target_id = target_arg
        .ident(0)
        .filter(|_| target_arg.len() == 1)
        .ok_or(form)?;
    let target = model
        .by_binding(target_id)
        .filter(|f| model.is_current(f))
        .ok_or_else(|| format!("Split target {target_id} is not a current body"))?;
    let plane = read_plane(*plane_arg, model, variables)?;
    let opts = match rest {
        [] => BTreeMap::new(),
        [options] => options.options()?,
        _ => return Err(form.into()),
    };
    if opts.keys().any(|key| *key != "keepTargetId") {
        return Err("Split supports keepTargetId; set names in view".into());
    }
    let keep_side = match opts.get("keepTargetId").map(|v| v.text()) {
        None | Some("true") | Some("\"negative\"") => Some(0),
        Some("\"positive\"") => Some(1),
        Some("false") => None,
        _ => return Err("keepTargetId must be true, false, \"negative\", or \"positive\"".into()),
    };
    let mut outputs = Vec::new();
    for (i, binding) in bindings.into_iter().enumerate() {
        let body = Item {
            id: if keep_side == Some(i) {
                target.body.id.clone()
            } else {
                binding.into()
            },
            name: target.body.name.clone(),
            hidden: false,
        };
        outputs.push(Feature {
            body,
            binding: binding.into(),
            declaration: declaration.clone(),
            geometry: Geometry::Split {
                target: target_id.into(),
                plane: plane.clone(),
                positive: i == 1,
            },
        });
    }
    model.consumed.insert(target_id.into());
    model.features.extend(outputs);
    Ok(())
}

fn read_plane(
    arg: Tokens<'_>,
    model: &Model,
    variables: &BTreeSet<&str>,
) -> Result<SplitPlane, String> {
    if arg.word(0) == "plane" {
        let args = arg.slice(1..arg.len()).list("(", ")")?;
        let [options] = args.as_slice() else {
            return Err("Expected plane({ point, normal })".into());
        };
        let opts = options.options()?;
        if opts.len() != 2 {
            return Err("Expected point and normal".into());
        }
        let point = read_vector::<3>(&opts, "point")?;
        let normal = read_vector::<3>(&opts, "normal")?;
        for field in point.into_iter().chain(normal) {
            field.validate(variables)?;
        }
        return Ok(SplitPlane::World {
            point: point.map(Tokens::span),
            normal: normal.map(Tokens::span),
        });
    }
    if arg.word(1) != "." || arg.word(2) != "face" {
        return Err("Split needs a plane or a box's named face".into());
    }
    let (binding, face) = box_face::read_ref(arg)?;
    let fixture = model
        .by_binding(binding)
        .filter(|f| model.is_current(f))
        .ok_or_else(|| format!("Cutting face body {binding} is missing"))?;
    if !fixture.has_box_faces() {
        return Err("Cutting faces must be on a box".into());
    }
    Ok(SplitPlane::Face {
        binding: binding.into(),
        face,
    })
}

pub(super) fn emit_split(
    model: &Model,
    source: &str,
    target: &str,
    plane: &SplitPlane,
    positive: bool,
    profiles: &ResolvedProfiles,
) -> String {
    let (p, n) = match plane {
        SplitPlane::World { point, normal } => (vector(source, point), vector(source, normal)),
        SplitPlane::Face { binding, face } => {
            let point = box_face::extents(model, source, binding)
                .expect("validated box face")
                .face_point(*face);
            (
                format!("[{}]", point.join(", ")),
                format!("{:?}", face.normal()),
            )
        }
    };
    let bound = bounds_expression(model, source, target, profiles);
    let op = if positive {
        "intersection"
    } else {
        "difference"
    };
    // In the plane's coordinates the target fits within [-reach, reach] on each axis.
    format!(
        "$split_p={p}; $split_normal={n}; $split_n=$split_normal/norm($split_normal); $split_axis=abs($split_n.z)<0.9?[0,0,1]:[1,0,0]; $split_u0=cross($split_axis,$split_n); $split_u=$split_u0/norm($split_u0); $split_v=cross($split_n,$split_u); $split_reach=1+norm($split_p)+{bound}; assert(norm($split_normal)>0, \"Cutting plane needs a nonzero normal\") {op}() {{ scadence_body_{target}(); multmatrix([[$split_u.x,$split_v.x,$split_n.x,$split_p.x],[$split_u.y,$split_v.y,$split_n.y,$split_p.y],[$split_u.z,$split_v.z,$split_n.z,$split_p.z],[0,0,0,1]]) translate([-$split_reach,-$split_reach,0]) cube([2*$split_reach,2*$split_reach,$split_reach]); }}"
    )
}

fn vector(source: &str, ranges: &[Range<usize>; 3]) -> String {
    let [x, y, z] = ranges.clone().map(|range| &source[range]);
    format!("[{x}, {y}, {z}]")
}

fn bounds_expression<'a>(
    model: &'a Model,
    source: &str,
    mut target: &'a str,
    profiles: &ResolvedProfiles,
) -> String {
    let mut reach = Vec::new();
    let ranges: Vec<_> = loop {
        match &model
            .by_binding(target)
            .expect("validated split target")
            .geometry
        {
            Geometry::Imported(mesh) => {
                reach.push(mesh.reach().to_string());
                break Vec::new();
            }
            Geometry::Box { at, size } => break at.iter().flatten().chain(size).collect(),
            Geometry::MoveFace {
                target: earlier,
                distance,
                ..
            } => {
                reach.push(format!("2*abs({})", &source[distance.clone()]));
                target = earlier;
            }
            Geometry::WallMove {
                target: earlier, ..
            } => {
                if let Some(prism) = profiles.wall_moves.get(target) {
                    reach.push(prism.reach().to_string());
                    break Vec::new();
                }
                target = earlier;
            }
            Geometry::SolidExtrude {
                sketch_backed: true,
                target: earlier,
                distance,
                ..
            } => {
                reach.push(format!("abs({})", &source[distance.clone()]));
                target = earlier;
            }
            Geometry::SolidExtrude {
                sketch_backed: false,
                ..
            } => {
                let extents = box_face::extents(model, source, target).expect("validated box face");
                reach.extend(
                    extents
                        .at
                        .into_iter()
                        .chain(extents.size)
                        .map(|field| format!("abs({field})")),
                );
                break Vec::new();
            }
            Geometry::Extrude {
                sketch, distance, ..
            } => {
                let sketch = model.sketch(sketch).unwrap();
                if sketch.attachment.is_some() {
                    reach.extend(
                        sketch
                            .world_translation(model, source)
                            .map(|p| format!("abs({p})")),
                    );
                }
                break sketch.bounds_fields().chain([distance]).collect();
            }
            Geometry::Cylinder { at, radius, height } => {
                break at.iter().chain([radius, height]).collect();
            }
            Geometry::Pattern { seed, axes } => {
                reach.extend(axes.iter().flatten().map(|axis| axis.reach(source)));
                target = seed;
            }
            Geometry::Split {
                target: earlier, ..
            }
            | Geometry::Boolean {
                target: earlier, ..
            }
            | Geometry::SeamTreatment {
                target: earlier, ..
            }
            | Geometry::RimTreatment {
                target: earlier, ..
            }
            | Geometry::EdgeTreatment {
                target: earlier, ..
            } => target = earlier,
        }
    };
    reach.extend(
        ranges
            .into_iter()
            .map(|span| format!("abs({})", &source[span.clone()])),
    );
    reach.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../../../../examples/split-plate.scadence");

    fn z_bounds(source: &str, id: &str) -> (f32, f32) {
        let output = crate::render_model(source, None).result.unwrap();
        let mesh = &output.bodies.iter().find(|(body, _)| body == id).unwrap().1;
        mesh.positions
            .iter()
            .map(|p| p[2])
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), z| {
                (lo.min(z), hi.max(z))
            })
    }

    #[test]
    fn named_face_follows_fixture_and_keeps_body_identity() {
        let model = read(EXAMPLE).unwrap();
        assert_eq!(model.feature("body_1").unwrap().binding, "lower");
        assert_eq!(model.feature("offcut").unwrap().body.name, "Offcut");
        assert_eq!(model.bodies().count(), 3);
        assert_eq!(z_bounds(EXAMPLE, "body_1"), (0.0, 4.0));
        assert_eq!(z_bounds(EXAMPLE, "offcut"), (4.0, 10.0));
        assert_eq!(z_bounds(EXAMPLE, "fixture"), (0.0, 4.0));
        let mut moved = EXAMPLE.replace("[68, 0, 0]", "[68, 0, 2]");
        assert_eq!(z_bounds(&moved, "body_1"), (0.0, 6.0));
        assert_eq!(z_bounds(&moved, "offcut"), (6.0, 10.0));
        let (span, value) = read(&moved).unwrap().visibility_edit(&moved, "body_1");
        moved.replace_range(span, &value);
        let reopened = read(&moved).unwrap();
        assert!(reopened.feature("body_1").unwrap().body.hidden);
        assert_eq!(reopened.feature("offcut").unwrap().body.name, "Offcut");
        let missed = EXAMPLE.replace("[68, 0, 0]", "[68, 0, 15]");
        assert!(
            crate::render_model(&missed, None)
                .result
                .err()
                .unwrap()
                .contains("no longer crosses")
        );
        assert!(
            read(&EXAMPLE.replace("face(\"top\")", "face(\"missing\")"))
                .unwrap_err()
                .contains("Unknown box face")
        );
    }

    #[test]
    fn split_function_inherits_names_without_receiver_or_result_aliases() {
        let unnamed = EXAMPLE.replace("offcut: { name: \"Offcut\" },", "");
        let model = read(&unnamed).unwrap();
        assert_eq!(model.feature("body_1").unwrap().body.name, "Plate");
        assert_eq!(model.feature("offcut").unwrap().body.name, "Plate");
        let positive_keeps = unnamed.replace("keepTargetId: true", "keepTargetId: \"positive\"");
        let model = read(&positive_keeps).unwrap();
        assert_eq!(model.feature("body_1").unwrap().binding, "offcut");
        assert_eq!(model.feature("lower").unwrap().body.name, "Plate");
        assert!(read(&unnamed.replace("split(body_1, ", "body_1.split(")).is_err());
        assert!(
            read(&unnamed.replace("keepTargetId: true", "result: { name: \"Offcut\" }")).is_err()
        );
    }

    #[test]
    fn tilted_world_plane_intersects_both_pieces() {
        let world = EXAMPLE.replace(
            r#"fixture.face("top")"#,
            "plane({ point: [30, 0, 5], normal: [0.1, 0, 1] })",
        );
        let (a, b) = z_bounds(&world, "body_1");
        let (c, d) = z_bounds(&world, "offcut");
        assert!((b - 8.0).abs() < 0.001 && (c - 2.0).abs() < 0.001);
        assert_eq!((a, d), (0.0, 10.0));
        let zero = world.replace("[0.1, 0, 1]", "[0, 0, 0]");
        assert!(crate::render_model(&zero, None).result.is_err());
    }
}
