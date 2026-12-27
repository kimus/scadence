use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineEditMode {
    Trim,
    Extend,
}

#[derive(Debug)]
pub struct LineEdit {
    pub key: String,
    pub span: [Point; 2],
    ends: [Option<Point>; 2],
    split_start: Option<Point>,
}

impl Topology {
    pub fn line_edit(
        &self,
        pick: Point,
        tolerance: f64,
        mode: LineEditMode,
    ) -> Result<Option<LineEdit>, String> {
        let Some((id, _, hit)) = self.snap(pick, tolerance) else {
            return Ok(None);
        };
        let selected = self.edges.iter().find(|e| e.key == id).unwrap();
        let (Some(key), Curve::Line(a, b), false) = (
            id.strip_suffix(".line"),
            &selected.curve,
            selected.construction,
        ) else {
            return Err("Pick a standalone profile line.".into());
        };
        if self
            .edges
            .iter()
            .any(|edge| edge.key != id && !edge.construction && edge.curve.param(hit).is_some())
        {
            return Err("Pick a line away from the shared junction.".into());
        }
        let length = norm(sub(*b, *a));
        let direction = mul(sub(*b, *a), length.recip());
        let at = |p| dot(sub(p, *a), direction);
        let cursor = at(pick).clamp(0., length);
        let mut hits: Vec<_> = self
            .edges
            .iter()
            .filter(|edge| edge.key != id && !edge.construction)
            .flat_map(|edge| line_hits(*a, *b, direction, &edge.curve))
            .flatten()
            .map(|p| (at(p), p))
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits.dedup_by(|a, b| (a.0 - b.0).abs() <= EPS);
        let (span, ends, split_start) = match mode {
            LineEditMode::Trim => {
                hits.retain(|(t, _)| *t > EPS && *t < length - EPS);
                if hits.is_empty() {
                    return Err("This line has no interior crossing to trim.".into());
                }
                let i = hits.partition_point(|(t, _)| *t < cursor);
                if [i.checked_sub(1), Some(i)]
                    .into_iter()
                    .flatten()
                    .any(|i| hits.get(i).is_some_and(|(t, _)| (cursor - t).abs() <= EPS))
                {
                    return Err("Pick one side of the crossing.".into());
                }
                let left = i.checked_sub(1).map(|i| hits[i].1);
                let right = hits.get(i).map(|(_, p)| *p);
                match (left, right) {
                    (None, Some(p)) => ([*a, p], [Some(p), None], None),
                    (Some(p), None) => ([p, *b], [None, Some(p)], None),
                    (Some(p), Some(q)) => ([p, q], [None, Some(p)], Some(q)),
                    (None, None) => unreachable!(),
                }
            }
            LineEditMode::Extend => {
                if (cursor - length * 0.5).abs() <= EPS {
                    return Err("Pick closer to the end you want to extend.".into());
                }
                let extending_start = cursor < length * 0.5;
                let hit = if extending_start {
                    hits.into_iter().rev().find(|(t, _)| *t < -EPS)
                } else {
                    hits.into_iter().find(|(t, _)| *t > length + EPS)
                };
                let (_, p) = hit.ok_or("No sketch boundary beyond this end.")?;
                if extending_start {
                    ([*a, p], [Some(p), None], None)
                } else {
                    ([*b, p], [None, Some(p)], None)
                }
            }
        };
        Ok(Some(LineEdit {
            key: key.to_owned(),
            span,
            ends,
            split_start,
        }))
    }
}

fn line_hits(a: Point, b: Point, direction: Point, curve: &Curve) -> [Option<Point>; 2] {
    match *curve {
        Curve::Line(p, q) => {
            let edge = sub(q, p);
            let det = cross(direction, edge);
            if det.abs() <= EPS * norm(edge) {
                return [None; 2];
            }
            let t = cross(sub(p, a), direction) / det;
            let hit = add(p, mul(edge, t));
            [curve.param(hit).map(|t| curve.at(t)), None]
        }
        Curve::Arc { center, radius, .. } => line_circle_hits(a, b, center, radius)
            .filter(|[a, b]| !near(*a, *b))
            .map_or([None; 2], |points| {
                points.map(|p| curve.param(p).map(|_| p))
            }),
    }
}

impl LineEdit {
    pub fn source_edit(
        &self,
        model: &Model,
        sketch_id: &str,
        source: &str,
    ) -> Result<(Range<usize>, String, bool), String> {
        let sketch = model
            .sketch(sketch_id)
            .ok_or("Sketch is no longer available.")?;
        let i = sketch
            .keys
            .iter()
            .position(|k| k == &self.key)
            .ok_or("Line no longer matches the sketch.")?;
        let Drawing::Line {
            ends,
            end_spans,
            construction: false,
        } = &sketch.drawings[i]
        else {
            return Err("Pick a standalone profile line.".into());
        };
        if let Some(relation) = sketch.constraints.iter().find(|relation| {
            relation.refs.iter().any(|reference| {
                reference == &self.key
                    || reference
                        .split_once('.')
                        .is_some_and(|(key, _)| key == self.key)
            })
        }) {
            return Err(format!(
                "Remove constraint {} before editing this line.",
                relation.id
            ));
        }
        if self.split_start.is_some() && !matches!(sketch.container, Some((_, true))) {
            return Err(
                "Splitting a line needs keyed drawings to keep existing references stable.".into(),
            );
        }
        // Even a line outside a stored path could partition its region after an extension.
        if let Some(feature) = model.features.iter().find(|step| {
            matches!(&step.geometry, Geometry::Extrude { sketch, .. } if sketch == sketch_id)
        }) {
            return Err(format!("This sketch drives {}. Its History boundary may change.", feature.binding));
        }
        let edge_name = format!("{}.line", self.key);
        for (drawing, key) in sketch.drawings.iter().zip(&sketch.keys) {
            let Drawing::Line { ends, .. } = drawing else {
                continue;
            };
            for end in ends {
                let unsafe_link = match end {
                    LineEnd::OnEdge { edge, at } if *edge == edge_name => {
                        match source[at.clone()].trim().parse::<f64>() {
                            Ok(0.) => self.ends[0].is_some(),
                            Ok(1.) => self.ends[1].is_some(),
                            _ => true,
                        }
                    }
                    LineEnd::Intersection(edges) => edges.contains(&edge_name),
                    _ => false,
                };
                if unsafe_link {
                    return Err(format!(
                        "{key} links to this line. Editing it would change that reference."
                    ));
                }
            }
        }
        let replaces_link_or_expression = (0..2).any(|i| {
            if self.ends[i].is_none() {
                return false;
            }
            match &ends[i] {
                LineEnd::Point(fields) => fields
                    .iter()
                    .any(|r| source[r.clone()].trim().parse::<f64>().is_err()),
                _ => true,
            }
        });
        let range = sketch.drawing_spans[i].clone();
        let point = |[x, y]: Point| format!("[{x},{y}]");
        let mut text = source[range.clone()].to_owned();
        let mut changed = end_spans
            .iter()
            .zip(self.ends)
            .filter_map(|(r, p)| Some((r, point(p?))))
            .collect::<Vec<_>>();
        changed.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        for (r, value) in changed {
            text.replace_range(r.start - range.start..r.end - range.start, &value);
        }
        if let Some(p) = self.split_start {
            let key = (1..)
                .map(|n| format!("line_{n}"))
                .find(|k| !sketch.keys.contains(k) && !source.contains(&format!("\"{k}.")))
                .unwrap();
            let from = point(p);
            let to = &source[end_spans[1].clone()];
            text.push_str(&format!(", {key}: line({{ from: {from}, to: {to} }})"));
        }
        Ok((range, text, replaces_link_or_expression))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(drawings: &str) -> String {
        format!(
            "// scadence-model:1\nconst offset = 2;\nconst profile = sketch({{ drawings: {{ {drawings} }} }});"
        )
    }

    fn topology(source: &str) -> Topology {
        crate::render_model(source, None)
            .result
            .unwrap()
            .outline
            .remove(0)
            .topology
            .unwrap()
    }

    fn trim(t: &Topology, x: f64) -> Result<Option<LineEdit>, String> {
        t.line_edit([x, 0.], 0.1, LineEditMode::Trim)
    }

    #[test]
    fn trim_middle_keeps_both_ends_and_preserves_source() {
        let source = source(concat!(
            "edge: line({ to: [12, offset-2], /* kept */ from: [0,0] }), ",
            "left: line({ from: [3,-4], to: [3,0] }), ",
            "upper: line({ from: [3,0], to: [3,4] }), ",
            "right: line({ from: [9,-2], to: [9,2] }), ",
            "construction: line({ from: [6,-4], to: [6,4], construction: true })"
        ));
        let topology = topology(&source);
        let edit = trim(&topology, 5.).unwrap().unwrap();
        assert_eq!(edit.span, [[3., 0.], [9., 0.]]);
        assert!(trim(&topology, 3.).is_err());
        let model = read(&source).unwrap();
        let (r, text, _) = edit.source_edit(&model, "profile", &source).unwrap();
        let mut candidate = source.clone();
        candidate.replace_range(r, &text);
        assert!(candidate.contains("edge: line({ to: [3,0], /* kept */ from: [0,0] }), line_1: line({ from: [9,0], to: [12, offset-2] })"));
        assert!(candidate.contains("construction: line"));
        assert!(read(&candidate).is_ok());
        assert_eq!(
            trim(&topology, 1.).unwrap().unwrap().span,
            [[0., 0.], [3., 0.]]
        );
        assert_eq!(
            trim(&topology, 11.).unwrap().unwrap().span,
            [[9., 0.], [12., 0.]]
        );
    }

    #[test]
    fn extend_respects_finite_boundaries_and_nearest_forward_hit() {
        let source = source(concat!(
            "edge: line({ from: [0,0], to: [4,0] }), ",
            "left: line({ from: [-5,-4], to: [-5,4] }), ",
            "construction: line({ from: [5,-4], to: [5,4], construction: true }), ",
            "miss: line({ from: [6,1], to: [6,4] }), ",
            "round: slot({ at: [12,0], width: 4, length: 10, angle: 0 }), ",
            "behind: line({ from: [20,-4], to: [20,4] })"
        ));
        let topology = topology(&source);
        let extend = |x| topology.line_edit([x, 0.], 0.1, LineEditMode::Extend);
        assert_eq!(extend(3.5).unwrap().unwrap().span, [[4., 0.], [7., 0.]]);
        assert_eq!(extend(0.5).unwrap().unwrap().span, [[0., 0.], [-5., 0.]]);
        assert!(extend(2.).is_err());
        assert!(
            trim(&topology, 3.)
                .unwrap_err()
                .contains("no interior crossing")
        );
        let tangent = Curve::Arc {
            center: [4., 2.],
            radius: 2.,
            start: -std::f64::consts::PI,
            sweep: std::f64::consts::PI,
        };
        assert_eq!(line_hits([0., 0.], [3., 0.], [1., 0.], &tangent), [None; 2]);
        let collinear = Curve::Line([3., 0.], [5., 0.]);
        assert_eq!(
            line_hits([0., 0.], [3., 0.], [1., 0.], &collinear),
            [None; 2]
        );
    }

    #[test]
    fn edits_guard_references_and_allow_links_on_the_untouched_end() {
        let fixture = |t| {
            source(&format!(
                "edge: line({{ from: [0,0], to: [12,0] }}), crossing: line({{ from: [9,-4], to: [9,4] }}), dependent: line({{ from: {{ edge: \"edge.line\", t: {t} }}, to: [0,3] }})"
            ))
        };
        let edit = trim(&topology(&fixture(0.)), 11.).unwrap().unwrap();
        for (t, allowed) in [(0., true), (0.25, false), (1., false)] {
            let source = fixture(t);
            let result = edit.source_edit(&read(&source).unwrap(), "profile", &source);
            assert_eq!(result.is_ok(), allowed);
        }
        let source = fixture(0.).replace(
            " } });",
            ", panel: rectangle({ at: [20,10], size: [10,10] }) } });",
        ) + "\nconst solid = extrude(profile, { distance: 4 });";
        let result = edit.source_edit(&read(&source).unwrap(), "profile", &source);
        assert!(result.unwrap_err().contains("drives solid"));
    }

    #[test]
    fn trim_cannot_retarget_a_constrained_endpoint() {
        let source = source(concat!(
            "edge: line({ from: [0,0], to: [12,0] }), ",
            "crossing: line({ from: [9,-4], to: [9,4] })"
        ))
        .replace(
            " } });",
            " }, constraints: { anchor: fixed({ refs: [\"edge.to\"] }) } });",
        );
        let edit = trim(&topology(&source), 11.).unwrap().unwrap();
        let result = edit.source_edit(&read(&source).unwrap(), "profile", &source);
        assert!(result.unwrap_err().contains("constraint anchor"));
    }
}
