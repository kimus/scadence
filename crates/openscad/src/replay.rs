//! Semantic construction steps for a read-only replay of a native model.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::model::{self, Drawing, Geometry, LineEnd, SplitPlane};
use crate::{DiskFiles, TrackedRender, evaluate_model, sketch_values, tracked, with_resolver};

#[derive(Debug)]
pub struct Step {
    pub declaration: Range<usize>,
    pub operation: &'static str,
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
    pub dimensions: Result<Vec<Dimension>, String>,
}

#[derive(Debug)]
pub struct Dimension {
    pub label: String,
    pub expression: String,
    pub value: f64,
}

pub fn plan(source: &str, path: Option<&Path>) -> Result<Vec<Step>, String> {
    let model = model::read(source)?;
    let parameters = model.parameter_source(source);
    with_resolver(path, &DiskFiles::default(), |resolver, directory| {
        Ok(plan_with(source, &model, |fields| {
            sketch_values(&parameters, fields, resolver, directory)
        }))
    })
}

fn plan_source(source: &str) -> Result<Vec<Step>, String> {
    let model = model::read(source)?;
    let evaluate = crate::source_scalar_evaluator(&model, source)?;
    Ok(plan_with(source, &model, evaluate))
}

fn plan_with(
    source: &str,
    model: &model::Model,
    evaluate: impl Fn(&[&str]) -> Result<Vec<f64>, String>,
) -> Vec<Step> {
    let mut entries = Vec::new();
    for sketch in &model.sketches {
        let mut fields = Vec::new();
        if let Some(origin) = &sketch.origin {
            add_fields(&mut fields, "Origin ", ["X", "Y", "Z"], origin);
        }
        for (key, drawing) in sketch.keys.iter().zip(&sketch.drawings) {
            let prefix = format!("{key} ");
            match drawing {
                Drawing::Rectangle {
                    fields: spans,
                    radius,
                    ..
                } => {
                    add_fields(&mut fields, &prefix, ["X", "Y", "Width", "Height"], spans);
                    if let Some(radius) = radius {
                        fields.push((format!("{prefix}Radius"), radius));
                    }
                }
                Drawing::Slot { fields: spans } => {
                    add_fields(
                        &mut fields,
                        &prefix,
                        ["X", "Y", "Width", "Length", "Angle"],
                        spans,
                    );
                }
                Drawing::Circle { fields: spans } => {
                    add_fields(&mut fields, &prefix, ["X", "Y", "Radius"], spans);
                }
                Drawing::Arc { fields: spans, .. } => {
                    add_fields(
                        &mut fields,
                        &prefix,
                        ["X", "Y", "Start X", "Start Y", "End X", "End Y"],
                        spans,
                    );
                }
                Drawing::Line { ends, .. } => {
                    for (end, name) in ends.iter().zip(["Start", "End"]) {
                        match end {
                            LineEnd::Point(point) => {
                                add_fields(
                                    &mut fields,
                                    &format!("{prefix}{name} "),
                                    ["X", "Y"],
                                    point,
                                );
                            }
                            LineEnd::OnEdge { at, .. } => {
                                fields.push((format!("{prefix}{name} position"), at))
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        entries.push((
            Step {
                declaration: sketch.declaration.clone(),
                operation: "Sketch",
                outputs: vec![sketch.item.id.clone()],
                inputs: sketch
                    .attachment
                    .iter()
                    .map(|attach| attach.target.clone())
                    .collect(),
                dimensions: Ok(Vec::new()),
            },
            fields,
        ));
    }
    let mut features = model.features.iter().peekable();
    while let Some(feature) = features.next() {
        let inputs = model::inputs(feature).map(str::to_owned).collect();
        let mut outputs = vec![feature.binding.clone()];
        while features
            .peek()
            .is_some_and(|next| next.declaration == feature.declaration)
        {
            outputs.push(features.next().unwrap().binding.clone());
        }
        entries.push((
            Step {
                declaration: feature.declaration.clone(),
                operation: feature.operation(),
                outputs,
                inputs,
                dimensions: Ok(Vec::new()),
            },
            feature_fields(&feature.geometry),
        ));
    }
    entries.sort_by_key(|(step, _)| step.declaration.start);
    entries
        .into_iter()
        .map(|(mut step, fields)| {
            if !fields.is_empty() {
                let expressions: Vec<_> = fields
                    .iter()
                    .map(|(_, span)| source[(*span).clone()].trim())
                    .collect();
                step.dimensions = evaluate(&expressions).map(|values| {
                    fields
                        .into_iter()
                        .zip(expressions)
                        .zip(values)
                        .map(|(((label, _), expression), value)| Dimension {
                            label,
                            expression: expression.into(),
                            value,
                        })
                        .collect()
                });
            }
            step
        })
        .collect()
}

/// Evaluate the committed state after a step from this same source snapshot.
pub fn render_boundary(source: &str, path: Option<&Path>, step: &Step) -> TrackedRender {
    tracked(path, |resolver, directory| {
        let model = model::read_through(source, step.declaration.end)?;
        evaluate_model(model, source, resolver, directory, None, false, None)
            .map(|(solid, _)| solid)
    })
}

/// Advance each committed state once; the presenter owns and reuses the returned geometry.
pub struct Replay {
    source: String,
    path: Option<PathBuf>,
    steps: Vec<Step>,
    next: usize,
}

impl Replay {
    pub fn new(source: String, path: Option<PathBuf>) -> Result<Self, String> {
        let steps = plan(&source, path.as_deref())?;
        Ok(Self {
            source,
            path,
            steps,
            next: 0,
        })
    }

    pub fn new_from_source(source: String, path: Option<PathBuf>) -> Result<Self, String> {
        let steps = plan_source(&source)?;
        Ok(Self {
            source,
            path,
            steps,
            next: 0,
        })
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn advance(&mut self) -> Option<Result<crate::Rendered, String>> {
        self.advance_with(|source, path, step| match step {
            Some(step) => render_boundary(source, path, step).result,
            None => crate::render_model(source, path).result,
        })
    }

    pub fn advance_with(
        &mut self,
        render: impl FnOnce(&str, Option<&Path>, Option<&Step>) -> Result<crate::Rendered, String>,
    ) -> Option<Result<crate::Rendered, String>> {
        let step = self.steps.get(self.next)?;
        self.next += 1;
        let result = (|| {
            step.dimensions.as_ref().map_err(Clone::clone)?;
            let render = render(
                &self.source,
                self.path.as_deref(),
                (self.next != self.steps.len()).then_some(step),
            )?;
            if let Some((binding, issue)) =
                render.step_issues.iter().find(|(_, issue)| !issue.blocked)
            {
                return Err(format!("{binding}: {}", issue.message));
            }
            Ok(render)
        })()
        .map_err(|error| format!("{} {}: {error}", step.operation, step.outputs.join(", ")));
        if result.is_err() {
            self.next = self.steps.len();
        }
        Some(result)
    }
}

type Field<'a> = (String, &'a Range<usize>);

fn add_fields<'a, const N: usize>(
    fields: &mut Vec<Field<'a>>,
    prefix: &str,
    labels: [&str; N],
    spans: &'a [Range<usize>; N],
) {
    fields.extend(
        labels
            .into_iter()
            .zip(spans)
            .map(|(label, span)| (format!("{prefix}{label}"), span)),
    );
}

fn feature_fields(geometry: &Geometry) -> Vec<Field<'_>> {
    let mut fields = Vec::new();
    match geometry {
        Geometry::Box { size, .. } => {
            add_fields(&mut fields, "", ["Width", "Depth", "Height"], size)
        }
        Geometry::Cylinder { radius, height, .. } => {
            fields.push(("Radius".into(), radius));
            fields.push(("Height".into(), height));
        }
        Geometry::Extrude { distance, .. }
        | Geometry::SolidExtrude { distance, .. }
        | Geometry::MoveFace { distance, .. }
        | Geometry::WallMove { distance, .. } => fields.push(("Distance".into(), distance)),
        Geometry::EdgeTreatment { kind, amount, .. }
        | Geometry::SeamTreatment { kind, amount, .. }
        | Geometry::RimTreatment { kind, amount, .. } => fields.push((
            if kind.label() == "Fillet" {
                "Radius"
            } else {
                "Distance"
            }
            .into(),
            amount,
        )),
        Geometry::Pattern { axes, .. } => {
            for (name, axis) in ["X", "Y", "Z"].into_iter().zip(axes.iter()) {
                if let Some(axis) = axis {
                    fields.push((format!("{name} Count"), &axis.count));
                    let label = if axis.total { "Distance" } else { "Spacing" };
                    fields.push((format!("{name} {label}"), &axis.distance));
                }
            }
        }
        Geometry::Split {
            plane: SplitPlane::World { point, normal },
            ..
        } => {
            add_fields(&mut fields, "Point ", ["X", "Y", "Z"], point);
            add_fields(&mut fields, "Normal ", ["X", "Y", "Z"], normal);
        }
        _ => {}
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_replay_resolves_dimensions_and_exposes_each_boundary() {
        let source = "// scadence-model:1\nconst width = parameter(10);\nconst plate = box({ size: [width * 2, 10, 4] });\nconst cutter = box({ size: [1, 1, 1] });\nview({ items: { cutter: { visible: false } } });";
        let mut replay = Replay::new_from_source(source.into(), None).unwrap();
        assert_eq!(replay.steps()[0].dimensions.as_ref().unwrap()[0].value, 20.);
        assert_eq!(
            replay
                .advance_with(|source, _, boundary| {
                    let end = boundary.unwrap().declaration.end;
                    assert!(source[..end].contains("const plate"));
                    assert!(!source[..end].contains("const cutter"));
                    Err("stop".into())
                })
                .unwrap()
                .unwrap_err(),
            "Box plate: stop"
        );
        assert!(replay.advance_with(|_, _, _| unreachable!()).is_none());
    }

    #[test]
    fn replays_the_authored_pegboard_order_and_references() {
        let source = include_str!("../../../examples/pegboard-finished.scadence");
        let steps = plan(source, None).unwrap();
        assert_eq!(
            steps.iter().map(|s| s.operation).collect::<Vec<_>>(),
            [
                "Box",
                "Fillet",
                "Sketch",
                "Extrude",
                "Linear Pattern",
                "Sketch",
                "Extrude",
                "Linear Pattern",
                "Subtract",
                "Subtract",
                "Chamfer",
                "Chamfer",
            ]
        );
        assert_eq!(steps[3].inputs, ["sketch_2"]);
        assert_eq!(steps[8].inputs, ["roundedPlate", "pattern_4"]);
        assert_eq!(steps[0].dimensions.as_ref().unwrap()[2].value, 4.);
    }

    #[test]
    fn boundary_keeps_inputs_until_their_consuming_step() {
        let source = "// scadence-model:1\nconst plate = box({ size: [10, 10, 4] });\nconst cutter = box({ at: [3,3,0], size: [4,4,5] });\nconst result = subtract(plate, cutter);\nview({ items: { cutter: { visible: false } } });";
        let steps = plan(source, None).unwrap();
        let before = render_boundary(source, None, &steps[1]).result.unwrap();
        assert_eq!(
            before
                .bodies
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["plate", "cutter"]
        );
        let prefix = model::read_through(source, steps[1].declaration.end).unwrap();
        assert!(prefix.by_binding("cutter").unwrap().body.hidden);
        let after = render_boundary(source, None, &steps[2]).result.unwrap();
        let normal = crate::render_model(source, None).result.unwrap();
        let finished = model::read_through(source, steps[2].declaration.end).unwrap();
        assert_eq!(
            finished
                .bodies()
                .filter(|body| !body.body.hidden)
                .map(|body| body.binding.as_str())
                .collect::<Vec<_>>(),
            ["result"]
        );
        assert_eq!(
            after.bodies.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            normal.bodies.iter().map(|(id, _)| id).collect::<Vec<_>>()
        );
        assert_eq!(after.mesh.positions, normal.mesh.positions);
        assert_eq!(after.mesh.indices, normal.mesh.indices);
    }

    #[test]
    fn renders_the_sketch_based_movie_fixture() {
        let source = include_str!("../../../examples/pegboard-movie.scadence");
        let mut replay = Replay::new(source.into(), None).unwrap();
        let steps = replay.steps();
        assert_eq!(steps[0].operation, "Sketch");
        assert_eq!(steps[0].dimensions.as_ref().unwrap()[2].value, 200.);
        assert_eq!(steps[0].dimensions.as_ref().unwrap()[3].value, 200.);
        assert_eq!(steps[1].operation, "Extrude");
        assert_eq!(steps[1].dimensions.as_ref().unwrap()[0].value, 4.);
        while let Some(state) = replay.advance() {
            state.unwrap();
        }
    }

    #[test]
    fn renders_all_committed_pegboard_states() {
        let source = include_str!("../../../examples/pegboard-finished.scadence");
        let mut replay = Replay::new(source.into(), None).unwrap();
        assert_eq!(replay.steps().len(), 12);
        let mut seen = 0;
        let mut final_state = None;
        while let Some(state) = replay.advance() {
            seen += 1;
            final_state = Some(state.unwrap());
        }
        assert_eq!(seen, 12);
        let final_state = final_state.unwrap();
        let normal = crate::render_model(source, None).result.unwrap();
        assert_eq!(final_state.mesh.indices, normal.mesh.indices);
        assert_eq!(final_state.mesh.positions, normal.mesh.positions);
    }

    #[test]
    fn reports_the_earliest_failure_and_stops() {
        let source = r#"// scadence-model:1
const block = box({ size: [1,10,10] });
const eased = chamfer(block, { edges: [block.edge("top", "right")], distance: 2 });
const invalid = box({ size: [1/0, 10, 10] });
"#;
        let mut replay = Replay::new(source.into(), None).unwrap();
        assert_eq!(replay.advance().unwrap().unwrap().bodies.len(), 1);
        let error = replay.advance().unwrap().err().unwrap();
        assert!(error.starts_with("Chamfer eased:"), "{error}");
        assert!(replay.advance().is_none());
    }

    #[test]
    fn keeps_expressions_and_groups_split_outputs() {
        let source = "// scadence-model:1\nconst w = 5;\nconst body = box({ size: [2*w, 10, 4] });\nconst {negative, positive} = split(body, plane({ point: [5,0,0], normal: [1,0,0] }));";
        let steps = plan(source, None).unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].dimensions.as_ref().unwrap()[0].expression, "2*w");
        assert_eq!(steps[0].dimensions.as_ref().unwrap()[0].value, 10.);
        assert_eq!(steps[1].outputs, ["negative", "positive"]);
    }
}
