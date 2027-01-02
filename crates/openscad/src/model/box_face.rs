use super::*;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BoxFace {
    Left,
    Right,
    Front,
    Back,
    Bottom,
    Top,
}

impl BoxFace {
    pub const ALL: [Self; 6] = [
        Self::Left,
        Self::Right,
        Self::Front,
        Self::Back,
        Self::Bottom,
        Self::Top,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|face| face.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Front => "front",
            Self::Back => "back",
            Self::Bottom => "bottom",
            Self::Top => "top",
        }
    }

    pub fn orientation(self) -> (usize, i32) {
        match self {
            Self::Left => (0, -1),
            Self::Right => (0, 1),
            Self::Front => (1, -1),
            Self::Back => (1, 1),
            Self::Bottom => (2, -1),
            Self::Top => (2, 1),
        }
    }

    pub fn normal(self) -> [i32; 3] {
        let (axis, sign) = self.orientation();
        let mut normal = [0; 3];
        normal[axis] = sign;
        normal
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SolidExtrudeMode {
    Add,
    New,
}

impl SolidExtrudeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "Add to Body",
            Self::New => "New Body",
        }
    }
}

pub(super) fn read_ref(arg: Tokens<'_>) -> Result<(&str, BoxFace), String> {
    let form = "Expected a named box face, such as body.face(\"top\")";
    let binding = arg.ident(0).ok_or(form)?;
    if arg.word(1) != "." || arg.word(2) != "face" {
        return Err(form.into());
    }
    let args = arg.slice(3..arg.len()).list("(", ")")?;
    let [name] = args.as_slice() else {
        return Err(form.into());
    };
    let name: String =
        serde_json::from_str(name.text()).map_err(|_| "Face name must be a quoted string")?;
    let face = BoxFace::from_name(&name).ok_or_else(|| format!("Unknown box face {name}"))?;
    Ok((binding, face))
}

pub(super) fn read_extrude(
    model: &mut Model,
    binding: &str,
    selection: Tokens<'_>,
    distance: Range<usize>,
    opts: &Options<'_>,
    declaration: Range<usize>,
) -> Result<(), String> {
    let (target, face) = read_ref(selection)?;
    let input = model
        .by_binding(target)
        .filter(|feature| model.is_current(feature))
        .ok_or_else(|| format!("Extrude face target {target} must be a current body"))?;
    let sketch_backed = input.has_extrusion_caps(model);
    if !input.has_box_faces() && !sketch_backed {
        return Err(
            "Extrude supports full box faces and top or bottom caps of sketch extrusions".into(),
        );
    }
    let mode = if let Some(result) = opts.get("result") {
        let options = result.options()?;
        match (options.len(), options.get("mode").map(|mode| mode.text())) {
            (1, Some("\"add\"")) => SolidExtrudeMode::Add,
            (1, Some("\"new\"")) => SolidExtrudeMode::New,
            _ => {
                return Err(
                    "Solid-face Extrude supports result: { mode: \"add\" or \"new\" }".into(),
                );
            }
        }
    } else {
        SolidExtrudeMode::Add
    };
    let body = if mode == SolidExtrudeMode::Add {
        let body = input.body.clone();
        model.consumed.insert(target.into());
        body
    } else {
        Item {
            id: binding.into(),
            name: format!("Body {:02}", model.features.len() + 1),
            hidden: false,
        }
    };
    model.features.push(Feature {
        body,
        binding: binding.into(),
        declaration,
        geometry: Geometry::SolidExtrude {
            target: target.into(),
            face,
            sketch_backed,
            distance,
            mode,
        },
    });
    Ok(())
}

pub(super) struct Extents {
    pub at: [String; 3],
    pub size: [String; 3],
    // Extents are expressions; preserve ancestor validation when we lower a chain as one cube.
    checks: Vec<String>,
}

impl Extents {
    pub fn emit(&self) -> String {
        format!(
            "assert({}, \"Face movement needs a nonzero distance and positive finite remaining dimensions\") translate([{}]) cube([{}]);",
            self.checks.join(" && "),
            self.at.join(","),
            self.size.join(",")
        )
    }

    pub fn face_point(mut self, face: BoxFace) -> [String; 3] {
        let (axis, sign) = face.orientation();
        if sign > 0 {
            self.at[axis] = format!("({})+({})", self.at[axis], self.size[axis]);
        }
        self.at
    }
}

pub(super) fn extents(model: &Model, source: &str, binding: &str) -> Option<Extents> {
    resolved_extents(model, source, binding, None)
}

pub(super) fn resolved_extents(
    model: &Model,
    source: &str,
    binding: &str,
    rectangles: Option<&BTreeMap<String, [f64; 4]>>,
) -> Option<Extents> {
    let mut feature = model.by_binding(binding)?;
    let mut steps = Vec::new();
    let mut extents = loop {
        match &feature.geometry {
            Geometry::Box { at, size } => {
                let size = size.clone().map(|span| source[span].trim().to_owned());
                break Extents {
                    at: at.clone().map_or_else(
                        || ["0".into(), "0".into(), "0".into()],
                        |point| point.map(|span| source[span].trim().to_owned()),
                    ),
                    checks: size.iter().map(|size| positive_finite(size)).collect(),
                    size,
                };
            }
            Geometry::Extrude {
                sketch, distance, ..
            } => {
                let [x, y, w, h] = *rectangles?.get(&feature.binding)?;
                let [_, _, z] = model.sketch(sketch)?.translation(source);
                let height = source[distance.clone()].trim().to_owned();
                break Extents {
                    at: [x.to_string(), y.to_string(), z.to_owned()],
                    checks: vec![positive_finite(&height)],
                    size: [w.to_string(), h.to_string(), height],
                };
            }
            Geometry::MoveFace {
                target,
                box_backed: true,
                faces,
                distance,
            } => {
                for handle in faces {
                    let MoveHandle::Face(face) = handle else {
                        return None;
                    };
                    steps.push((*face, &source[distance.clone()], SolidExtrudeMode::Add));
                }
                feature = model.by_binding(target)?;
            }
            Geometry::SolidExtrude {
                target,
                face,
                sketch_backed,
                distance,
                mode,
            } if !sketch_backed || rectangles.is_some() => {
                steps.push((*face, &source[distance.clone()], *mode));
                feature = model.by_binding(target)?;
            }
            _ => return None,
        }
    };
    for (face, distance, mode) in steps.into_iter().rev() {
        let (axis, sign) = face.orientation();
        move_face(
            &mut extents.at[axis],
            &mut extents.size[axis],
            &mut extents.checks,
            sign,
            distance,
            mode,
        );
    }
    Some(extents)
}

pub(super) fn emit_cap<'a>(
    model: &'a Model,
    source: &str,
    mut feature: &'a Feature,
    profiles: &ResolvedProfiles,
) -> String {
    let mut steps = Vec::new();
    let (sketch, distance, linked) = loop {
        match &feature.geometry {
            Geometry::Extrude {
                sketch,
                distance,
                face,
            } => break (sketch, distance, face.is_some()),
            Geometry::SolidExtrude {
                target,
                face,
                sketch_backed: true,
                distance,
                mode,
            } => {
                if !matches!(face, BoxFace::Top | BoxFace::Bottom) {
                    return "assert(false, \"Side-face Extrude needs a rectangular sketch profile\");".into();
                }
                steps.push((*face, source[distance.clone()].trim(), *mode));
                feature = model.by_binding(target).expect("validated cap ancestor");
            }
            _ => unreachable!("a cap traces back to a sketch extrusion"),
        }
    };
    let [x, y, z] = model.sketch(sketch).unwrap().translation(source);
    let mut z = z.to_owned();
    let base = source[distance.clone()].trim();
    let mut height = base.to_owned();
    let mut checks = vec![positive_finite(base)];
    for (face, distance, mode) in steps.into_iter().rev() {
        move_face(
            &mut z,
            &mut height,
            &mut checks,
            face.orientation().1,
            distance,
            mode,
        );
    }
    let checks = checks.join(" && ");
    let profile = model.profile_scad(sketch, &feature.binding, linked, profiles);
    format!(
        "assert({checks}, \"Cap movement needs a nonzero distance and positive finite remaining thickness\") translate([{x},{y},{z}]) linear_extrude(height = {height}) {{ {profile} }}"
    )
}

fn positive_finite(value: &str) -> String {
    format!("(({value})>0 && (({value})-({value}))==0)")
}

fn move_face(
    origin: &mut String,
    length: &mut String,
    checks: &mut Vec<String>,
    sign: i32,
    distance: &str,
    mode: SolidExtrudeMode,
) {
    if sign < 0 {
        *origin = format!("({origin})-({distance})");
    } else if mode == SolidExtrudeMode::New {
        *origin = format!("({origin})+({length})");
    }
    *length = match mode {
        SolidExtrudeMode::Add => {
            checks.push(format!("(({distance})!=0)"));
            format!("({length})+({distance})")
        }
        SolidExtrudeMode::New => distance.to_owned(),
    };
    // Validate this step even when a later pull could restore a collapsed dimension.
    checks.push(positive_finite(length));
}

#[cfg(test)]
mod tests {
    use super::*;
    use scadence_viewport::Mesh;

    const INPUT: &str =
        "// scadence-model:1\nconst plate = box({ at: [2, -3, 1], size: [20, 10, 5] });\n";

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

    fn assert_body(rendered: &crate::Rendered, id: &str, expected: ([f32; 3], [f32; 3])) {
        let mesh = &rendered
            .bodies
            .iter()
            .find(|(body, _)| body == id)
            .unwrap()
            .1;
        assert_eq!(bounds(mesh), expected, "{id}");
    }

    #[test]
    fn all_six_names_extend_or_create_an_adjoining_slab() {
        for face in BoxFace::ALL {
            for mode in [SolidExtrudeMode::Add, SolidExtrudeMode::New] {
                let name = face.name();
                let result = if mode == SolidExtrudeMode::New {
                    ", result: { mode: \"new\" }"
                } else {
                    ""
                };
                let source = format!(
                    "{INPUT}const extension = extrude(plate.face(\"{name}\"), {{ distance: 4{result} }});\nview({{ items: {{ plate: {{ name: \"Plate\", visible: false }} }} }});"
                );
                let model = read(&source).unwrap();
                let rendered = crate::render_model(&source, None).result.unwrap();
                assert!(rendered.step_issues.is_empty());
                let (axis, sign) = face.orientation();
                let (mut lo, mut hi) = ([2., -3., 1.], [22., 7., 6.]);
                if mode == SolidExtrudeMode::Add {
                    if sign < 0 {
                        lo[axis] -= 4.;
                    } else {
                        hi[axis] += 4.;
                    }
                    assert_eq!(rendered.bodies.len(), 1);
                    assert_body(&rendered, "plate", (lo, hi));
                    let target = model.feature("plate").unwrap();
                    assert_eq!(target.binding, "extension");
                    assert_eq!(target.body.name, "Plate");
                    assert!(target.body.hidden);
                    assert!(model.is_referenced("plate"));
                } else {
                    assert_eq!(rendered.bodies.len(), 2);
                    assert_body(&rendered, "plate", (lo, hi));
                    if sign < 0 {
                        hi[axis] = lo[axis];
                        lo[axis] -= 4.;
                    } else {
                        lo[axis] = hi[axis];
                        hi[axis] += 4.;
                    }
                    assert_body(&rendered, "extension", (lo, hi));
                    assert!(!model.feature("extension").unwrap().body.hidden);
                    assert_eq!(model.feature("plate").unwrap().binding, "plate");
                }
            }
        }
    }

    #[test]
    fn extensions_follow_edits_and_can_drive_later_features() {
        let input = "const width = 20; const z = 1; const height = 5;\nconst plate = box({ at: [2, -3, z], size: [width, 10, height] });";
        let chain = "const tall = extrude(plate.face(\"top\"), { distance: 4 });\nconst slab = extrude(tall.face(\"left\"), { distance: 2, result: { mode: \"new\" } });";
        let source = format!("// scadence-model:1\n{input}\n{chain}\n");
        let edited = source
            .replace("width = 20", "width = 24")
            .replace("z = 1", "z = 2")
            .replace("height = 5", "height = 8");
        let rebuilt = crate::render_model(&edited, None).result.unwrap();
        assert_body(&rebuilt, "plate", ([2., -3., 2.], [26., 7., 14.]));
        assert_body(&rebuilt, "slab", ([0., -3., 2.], [2., 7., 14.]));

        let split = format!(
            "{edited}const block = box({{ size: [30, 30, 20] }});\nconst {{ negative, positive }} = split(block, tall.face(\"top\"));"
        );
        let split = crate::render_model(&split, None).result.unwrap();
        assert_body(&split, "block", ([0., 0., 0.], [30., 30., 14.]));
        assert_body(&split, "positive", ([0., 0., 14.], [30., 30., 20.]));
    }

    fn profile_selection(source: &str, points: &[[f64; 2]]) -> String {
        let preview = crate::render_model(source, None).result.unwrap();
        let topology = preview.outline[0].topology.as_ref().unwrap();
        let faces = points
            .iter()
            .map(|&point| topology.face_at(point).unwrap())
            .collect();
        face::selection_source("outline", &topology.boundary(&faces).unwrap())
    }

    #[test]
    fn sketch_caps_follow_an_offset_linked_profile_with_a_hole() {
        let sketch = r#"// scadence-model:1
const width = 20;
const height = 5;
const outline = sketch({ plane: plane({ origin: [2, -3, 2], directions: XY_DIRECTIONS }), drawings: {
    rim: rectangle({ at: [0,0], size: [width,12] }),
    hole: rectangle({ at: [6,4], size: [4,4] })
} });
"#;
        let selection = profile_selection(sketch, &[[2., 2.]]);
        let code = format!(
            r#"{sketch}const plate = extrude({selection}, {{ distance: height }});
const tall = extrude(plate.face("top"), {{ distance: 4 }});
const low = extrude(tall.face("bottom"), {{ distance: 2 }});
const separate = extrude(low.face("bottom"), {{ distance: 3, result: {{ mode: "new" }} }});
view({{ items: {{ plate: {{ name: "Plate", visible: false }} }} }});
"#
        );
        let code = code
            .replace("width = 20", "width = 24")
            .replace("height = 5", "height = 8");
        let rendered = crate::render_model(&code, None).result.unwrap();
        assert!(rendered.step_issues.is_empty());
        assert_body(&rendered, "plate", ([2., -3., 0.], [26., 9., 14.]));
        assert_body(&rendered, "separate", ([2., -3., -3.], [26., 9., 0.]));
        let model = read(&code).unwrap();
        let plate = model.feature("plate").unwrap();
        assert!(plate.has_extrusion_caps(&model) && !plate.has_box_faces() && plate.body.hidden);
        assert_eq!(plate.body.name, "Plate");
        for (id, mesh) in &rendered.bodies {
            let volume = mesh
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| {
                    let [a, b, c] = tri.map(|i| mesh.positions[i as usize].map(f64::from));
                    (a[0] * (b[1] * c[2] - b[2] * c[1])
                        + a[1] * (b[2] * c[0] - b[0] * c[2])
                        + a[2] * (b[0] * c[1] - b[1] * c[0]))
                        / 6.
                })
                .sum::<f64>()
                .abs();
            let height = if id == "plate" { 14. } else { 3. };
            assert!(
                (volume - (24. * 12. - 16.) * height).abs() < 1e-4,
                "{id}: {volume}"
            );
        }
        let side = code.replace("plate.face(\"top\")", "plate.face(\"right\")");
        let rejected = crate::render_model(&side, None).result.unwrap();
        assert_eq!(
            rejected.step_issues["tall"].message,
            "Side-face Extrude needs a rectangular sketch profile"
        );
    }

    #[test]
    fn rectangular_sketch_extrusions_match_boxes_on_all_six_faces() {
        let sketch = r#"// scadence-model:1
const width = 10;
const outline = sketch({ drawings: { outer: rectangle({ at: [0,0], size: [width,10] }) } });
"#;
        let linked = profile_selection(sketch, &[[5., 5.]]);
        let cube = "// scadence-model:1\nconst plate = box({ size: [10,10,10] });\n";
        for face in BoxFace::ALL {
            for mode in ["", ", result: { mode: \"new\" }"] {
                let name = face.name();
                let tail = format!(
                    "const extension = extrude(plate.face(\"{name}\"), {{ distance: 4{mode} }});\n"
                );
                let expected = crate::render_model(&format!("{cube}{tail}"), None)
                    .result
                    .unwrap();
                for selection in ["outline", linked.as_str()] {
                    let source = format!(
                        "{sketch}const plate = extrude({selection}, {{ distance: 10 }});\n{tail}"
                    );
                    let actual = crate::render_model(&source, None).result.unwrap();
                    assert!(actual.step_issues.is_empty(), "{:?}", actual.step_issues);
                    assert_eq!(actual.bodies.len(), expected.bodies.len());
                    for (id, mesh) in &expected.bodies {
                        assert_body(&actual, id, bounds(mesh));
                    }
                }
            }
        }

        let edited = format!(
            r#"{sketch}const plate = extrude({linked}, {{ distance: 10 }});
const taller = extrude(plate.face("top"), {{ distance: 2 }});
const wider = extrude(taller.face("left"), {{ distance: 3 }});
const separate = extrude(wider.face("front"), {{ distance: 4, result: {{ mode: "new" }} }});
"#
        )
        .replace("width = 10", "width = 12");
        let rebuilt = crate::render_model(&edited, None).result.unwrap();
        assert_body(&rebuilt, "plate", ([-3., 0., 0.], [12., 10., 12.]));
        assert_body(&rebuilt, "separate", ([-3., -4., 0.], [12., 0., 12.]));
    }

    #[test]
    fn refuses_ambiguous_disconnected_caps() {
        let sketch = r#"// scadence-model:1
const outline = sketch({ drawings: {
    first: rectangle({ at: [0,0], size: [8,8] }),
    second: rectangle({ at: [12,0], size: [8,8] })
} });
"#;
        let selection = profile_selection(sketch, &[[2., 2.], [14., 2.]]);
        let code = format!(
            "{sketch}const base = extrude({selection}, {{ distance: 4 }});\nconst cap = extrude(base.face(\"top\"), {{ distance: 3 }});"
        );
        let solid = crate::render_model(&code, None).result.unwrap();
        assert_eq!(
            solid.step_issues["cap"].message,
            "Cap Extrude needs one connected sketch region"
        );
    }

    #[test]
    fn pushing_a_box_face_inward_keeps_the_opposite_face_and_body_id() {
        for face in BoxFace::ALL {
            let code = format!(
                "{INPUT}const pushed = extrude(plate.face({:?}), {{ distance: -2 }});",
                face.name()
            );
            let rendered = crate::render_model(&code, None).result.unwrap();
            let (axis, sign) = face.orientation();
            let (mut lo, mut hi) = ([2., -3., 1.], [22., 7., 6.]);
            if sign < 0 {
                lo[axis] += 2.;
            } else {
                hi[axis] -= 2.;
            }
            assert_eq!(rendered.bodies.len(), 1);
            assert_body(&rendered, "plate", (lo, hi));
        }
    }

    #[test]
    fn pushes_both_caps_of_a_rounded_sketch_extrusion_without_changing_its_footprint() {
        let code = r#"// scadence-model:1
const outline = rectangle({ at: [-5, 2], size: [10, 12], cornerRadius: 2 });
const plate = extrude(outline, { distance: 10 });
const low = extrude(plate.face("top"), { distance: -3 });
const raised = extrude(low.face("bottom"), { distance: -2 });
"#;
        let rendered = crate::render_model(code, None).result.unwrap();
        assert_body(&rendered, "plate", ([-5., 2., 2.], [5., 14., 7.]));
        let negative_new_body =
            code.replace("distance: -2", "distance: -2, result: { mode: \"new\" }");
        assert!(
            crate::render_model(&negative_new_body, None)
                .result
                .is_err()
        );
    }

    #[test]
    fn rejects_invalid_distances_modes_and_sources() {
        for distance in ["-5", "-6", "0", "1/0"] {
            let code = format!(
                "{INPUT}const tall = extrude(plate.face(\"top\"), {{ distance: {distance} }});\nconst end = extrude(tall.face(\"right\"), {{ distance: 2 }});"
            );
            assert!(
                crate::render_model(&code, None)
                    .result
                    .unwrap_err()
                    .contains("positive finite")
            );
        }
        let cases = [
            (
                "const x = extrude(plate.face(\"diagonal\"), { distance: 4 });",
                "Unknown box face",
            ),
            (
                "const x = extrude(plate.face(\"top\"), { distance: 4, result: { mode: \"cut\" } });",
                "supports result",
            ),
            (
                "const x = extrude(plate.face(\"top\"), { distance: 4 });\nconst y = extrude(plate.face(\"right\"), { distance: 4 });",
                "must be a current body",
            ),
            (
                "const copies = pattern(plate, { type: \"linear\", x: { count: 2, spacing: 40 } });\nconst x = extrude(copies.face(\"top\"), { distance: 4 });",
                "Extrude supports full box faces",
            ),
        ];
        for (code, message) in cases {
            assert!(
                read(&format!("{INPUT}{code}"))
                    .unwrap_err()
                    .contains(message)
            );
        }
    }
}
