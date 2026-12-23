use super::*;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
        .filter(|feature| model.is_current(feature) && feature.has_box_faces())
        .ok_or_else(|| format!("Extrude face target {target} must be a current box-shaped body"))?;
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
    positive: Vec<String>,
}

impl Extents {
    pub fn emit(&self) -> String {
        let checks = self
            .positive
            .iter()
            .map(|value| format!("(({value})>0 && (({value})-({value}))==0)"))
            .collect::<Vec<_>>()
            .join(" && ");
        format!(
            "assert({checks}, \"Solid-face Extrude needs positive finite box dimensions and distances\") translate([{}]) cube([{}]);",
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
                    positive: size.to_vec(),
                    size,
                };
            }
            Geometry::SolidExtrude {
                target,
                face,
                distance,
                mode,
            } => {
                steps.push((*face, &source[distance.clone()], *mode));
                feature = model.by_binding(target)?;
            }
            _ => return None,
        }
    };
    for (face, distance, mode) in steps.into_iter().rev() {
        let (axis, sign) = face.orientation();
        let origin = &extents.at[axis];
        let size = &extents.size[axis];
        if sign < 0 {
            extents.at[axis] = format!("({origin})-({distance})");
        } else if mode == SolidExtrudeMode::New {
            extents.at[axis] = format!("({origin})+({size})");
        }
        extents.size[axis] = match mode {
            SolidExtrudeMode::Add => format!("({size})+({distance})"),
            SolidExtrudeMode::New => distance.to_owned(),
        };
        extents.positive.push(distance.to_owned());
    }
    Some(extents)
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

    #[test]
    fn rejects_invalid_distances_modes_and_sources() {
        for distance in ["-3", "0", "1/0"] {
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
                "current box-shaped body",
            ),
            (
                "const copies = pattern(plate, { type: \"linear\", x: { count: 2, spacing: 40 } });\nconst x = extrude(copies.face(\"top\"), { distance: 4 });",
                "current box-shaped body",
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
