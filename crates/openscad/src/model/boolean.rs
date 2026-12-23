use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SolidOperation {
    Subtract,
    Intersect,
    Union,
}

impl SolidOperation {
    pub const ALL: [Self; 2] = [Self::Subtract, Self::Intersect];

    pub fn from_call(call: &str) -> Option<Self> {
        [Self::Subtract, Self::Intersect, Self::Union]
            .into_iter()
            .find(|op| op.call() == call)
    }

    pub fn call(self) -> &'static str {
        match self {
            Self::Subtract => "subtract",
            Self::Intersect => "intersect",
            Self::Union => "union",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Subtract => "Subtract",
            Self::Intersect => "Intersect",
            Self::Union => "Union",
        }
    }

    pub(super) fn scad(self, removed: bool) -> &'static str {
        if self == Self::Union {
            return "union";
        }
        if matches!(self, Self::Intersect) != removed {
            "intersection"
        } else {
            "difference"
        }
    }
}

pub(super) fn read_boolean(
    model: &mut Model,
    op: SolidOperation,
    rhs: Tokens<'_>,
    result: &str,
    removed: Option<&str>,
    declaration: Range<usize>,
) -> Result<(), String> {
    let args = rhs.slice(1..rhs.len()).list("(", ")")?;
    let form = || format!("Expected {}(target, otherBody)", op.call());
    let [target, cutter, rest @ ..] = args.as_slice() else {
        return Err(form());
    };
    let opts = match rest {
        [] => BTreeMap::new(),
        [options] => options.options()?,
        _ => return Err(form()),
    };
    if opts.keys().any(|key| match op {
        SolidOperation::Union => true,
        SolidOperation::Intersect => !matches!(*key, "keepRemoved" | "keepCutter"),
        SolidOperation::Subtract => *key != "keepRemoved",
    }) {
        return Err(format!(
            "Unsupported {} option; set names in view",
            op.label()
        ));
    }
    let keep_removed = match opts.get("keepRemoved").map(|v| v.text()) {
        None | Some("false") => false,
        Some("true") => true,
        _ => return Err("keepRemoved must be true or false".into()),
    };
    let keep_cutter = match opts.get("keepCutter").map(|v| v.text()) {
        Some("false") => false,
        None | Some("true") => op != SolidOperation::Union,
        _ => return Err("keepCutter must be true or false".into()),
    };
    if keep_removed != removed.is_some() {
        return Err(if keep_removed {
            "Bind both result and removed when keepRemoved is true"
        } else {
            "Bind one result unless keepRemoved is true"
        }
        .into());
    }
    let target_id = target
        .ident(0)
        .filter(|_| target.len() == 1)
        .ok_or_else(|| format!("{} needs one solid target", op.label()))?;
    let cutter_id = cutter
        .ident(0)
        .filter(|_| cutter.len() == 1)
        .ok_or_else(|| format!("{} needs one solid cutter", op.label()))?;
    if target_id == cutter_id {
        return Err("Choose a cutter different from the target".into());
    }
    let target = model
        .by_binding(target_id)
        .filter(|f| model.is_current(f))
        .ok_or_else(|| {
            format!(
                "{} target {target_id} is not a current solid body",
                op.label()
            )
        })?;
    if !model
        .by_binding(cutter_id)
        .is_some_and(|f| model.is_current(f))
    {
        return Err(format!(
            "{} cutter {cutter_id} is not a current solid body",
            op.label()
        ));
    }
    let mut body = target.body.clone();
    model.consumed.insert(target_id.into());
    if !keep_cutter {
        model.consumed.insert(cutter_id.into());
    }
    for (binding, removed) in [(result, false)]
        .into_iter()
        .chain(removed.map(|binding| (binding, true)))
    {
        if removed {
            body.id = binding.into();
        }
        model.features.push(Feature {
            body: body.clone(),
            binding: binding.into(),
            declaration: declaration.clone(),
            geometry: Geometry::Boolean {
                op,
                target: target_id.into(),
                cutter: cutter_id.into(),
                removed,
            },
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../../../../.data/example/subtract-pocket.scadence");

    fn volume(mesh: &scadence_viewport::Mesh) -> f64 {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|indices| {
                let [a, b, c] = [indices[0], indices[1], indices[2]]
                    .map(|i| mesh.positions[i as usize].map(f64::from));
                (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum::<f64>()
            .abs()
    }

    #[test]
    fn pocket_preserves_target_and_cutter_as_removed_material_rebuilds() {
        for (source, expected) in [
            (EXAMPLE.to_owned(), [17400., 600., 1200.]),
            (
                EXAMPLE.replace("pocketWidth = 15", "pocketWidth = 20"),
                [17200., 800., 1600.],
            ),
        ] {
            let model = read(&source).unwrap();
            assert_eq!(model.feature("body_1").unwrap().binding, "plate");
            assert_eq!(model.feature("body_1").unwrap().body.name, "Plate");
            let piece = &model.feature("offcut").unwrap().body;
            assert_eq!(piece.name, "Removed material");
            assert!(piece.hidden);
            let rendered = crate::render_model(&source, None).result.unwrap();
            assert_eq!(rendered.bodies.len(), 3);
            for (id, expected) in ["body_1", "offcut", "cutter"].into_iter().zip(expected) {
                let mesh = &rendered
                    .bodies
                    .iter()
                    .find(|(body, _)| body == id)
                    .unwrap()
                    .1;
                assert!(
                    (volume(mesh) - expected).abs() < 0.001,
                    "{id}: {}",
                    volume(mesh)
                );
            }
        }
        let single = EXAMPLE.replace("const { result: plate, removed: offcut } = subtract(body_1, cutter, { keepRemoved: true });", "const plate = subtract(body_1, cutter);");
        assert_eq!(
            crate::render_model(&single, None)
                .result
                .unwrap()
                .bodies
                .len(),
            2
        );
    }

    #[test]
    fn intersect_keeps_overlap_and_can_retain_the_complement() {
        let source = include_str!("../../../../.data/example/intersect-overlap.scadence");
        let model = read(source).unwrap();
        assert_eq!(model.feature("body_1").unwrap().binding, "overlap");
        assert_eq!(model.feature("body_1").unwrap().body.name, "Overlap");
        assert!(model.feature("remainder").unwrap().body.hidden);
        for (source, expected) in [
            (source.to_owned(), [600., 17400., 1200.]),
            (
                source.replace("cutterWidth = 15", "cutterWidth = 20"),
                [800., 17200., 1600.],
            ),
        ] {
            let rendered = crate::render_model(&source, None).result.unwrap();
            assert_eq!(rendered.bodies.len(), 3);
            for (id, expected) in ["body_1", "remainder", "cutter"].into_iter().zip(expected) {
                let mesh = &rendered
                    .bodies
                    .iter()
                    .find(|(body, _)| body == id)
                    .unwrap()
                    .1;
                assert!(
                    (volume(mesh) - expected).abs() < 0.001,
                    "{id}: {}",
                    volume(mesh)
                );
            }
        }
        let miss = source.replace("at: [20, 10, 6]", "at: [80, 10, 6]");
        assert!(
            crate::render_model(&miss, None)
                .result
                .err()
                .unwrap()
                .contains("bodies do not overlap")
        );
        let single = source.replace("const { result: overlap, removed: remainder } = intersect(body_1, cutter, { keepRemoved: true });", "const overlap = intersect(body_1, cutter);");
        assert_eq!(
            crate::render_model(&single, None)
                .result
                .unwrap()
                .bodies
                .len(),
            2
        );
    }

    #[test]
    fn rejects_wrong_operands_and_reports_empty_outputs() {
        assert!(
            read(&EXAMPLE.replace("subtract(body_1, cutter", "subtract(body_1, profile")).is_err()
        );
        assert!(
            read(&EXAMPLE.replace("subtract(body_1, cutter", "subtract(body_1, [cutter]")).is_err()
        );
        assert!(read(&EXAMPLE.replace("keepRemoved: true", "keepRemoved: false")).is_err());
        let miss = EXAMPLE.replace("at: [20, 10, 6]", "at: [80, 10, 6]");
        let output = crate::render_model(&miss, None).result.unwrap();
        assert!(output.diagnostics.contains("no removed piece"));
        assert!(!output.bodies.iter().any(|(id, _)| id == "offcut"));
        let covered = EXAMPLE.replace(
            "at: [20, 10, 6], size: [pocketWidth, 10, 8]",
            "at: [-1, -1, -1], size: [80, 40, 20]",
        );
        assert!(
            crate::render_model(&covered, None)
                .result
                .err()
                .unwrap()
                .contains("entire target")
        );
    }
}
