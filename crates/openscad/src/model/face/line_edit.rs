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
    pub remove: bool,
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
                    return Ok(Some(LineEdit {
                        key: key.to_owned(),
                        span: [*a, *b],
                        remove: true,
                        ends: [None, None],
                        split_start: None,
                    }));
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
            remove: false,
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

#[derive(Clone, Copy)]
pub enum LineEditScalars {
    OpenScad,
    Source,
}

impl LineEdit {
    pub fn source_edit(
        &self,
        model: &Model,
        sketch_id: &str,
        source: &str,
    ) -> Result<(Range<usize>, String, bool), String> {
        self.source_edit_with(model, sketch_id, source, LineEditScalars::OpenScad)
    }

    pub fn source_edit_with(
        &self,
        model: &Model,
        sketch_id: &str,
        source: &str,
        scalars: LineEditScalars,
    ) -> Result<(Range<usize>, String, bool), String> {
        if self.remove {
            let (range, replacement) = delete_lines_with(
                model,
                sketch_id,
                source,
                &BTreeSet::from([self.key.clone()]),
                scalars,
            )?;
            return Ok((range, replacement, false));
        }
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
        require_unconstrained(sketch, &self.key)?;
        if self.split_start.is_some() && !matches!(sketch.container, Some((_, true))) {
            return Err(
                "Splitting a line needs keyed drawings to keep existing references stable.".into(),
            );
        }
        let edge_name = format!("{}.line", self.key);
        let mut edits = fixed_links(
            model,
            sketch,
            source,
            scalars,
            |j| j == i,
            |end| match end {
                LineEnd::OnEdge { edge, at } if *edge == edge_name => {
                    match source[at.clone()].trim().parse::<f64>() {
                        Ok(0.) => self.ends[0].is_some(),
                        Ok(1.) => self.ends[1].is_some(),
                        _ => true,
                    }
                }
                LineEnd::Intersection(edges) => edges.contains(&edge_name),
                _ => false,
            },
        )?;
        let detaches_links = !edits.is_empty();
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
        edits.push((range, text));
        let (range, text) = combine_edits(source, edits);
        preserve_extrusions(model, sketch, source, &range, &text, scalars)?;
        Ok((range, text, replaces_link_or_expression || detaches_links))
    }
}

impl Topology {
    pub fn sketch_line(&self, key: &str) -> Option<[Point; 2]> {
        let edge = self
            .edges
            .iter()
            .find(|e| e.key.strip_suffix(".line") == Some(key))?;
        match edge.curve {
            Curve::Line(a, b) => Some([a, b]),
            _ => None,
        }
    }
}

fn combine_edits(source: &str, mut edits: Vec<(Range<usize>, String)>) -> (Range<usize>, String) {
    edits.sort_by_key(|(span, _)| span.start);
    let range = edits.first().unwrap().0.start..edits.last().unwrap().0.end;
    let mut text = source[range.clone()].to_owned();
    for (span, value) in edits.into_iter().rev() {
        text.replace_range(span.start - range.start..span.end - range.start, &value);
    }
    (range, text)
}

fn sketch_geometry(
    model: &Model,
    sketch: &Sketch,
    source: &str,
    scalars: LineEditScalars,
) -> Result<SketchGeometry, String> {
    match scalars {
        LineEditScalars::OpenScad => {
            let parameters = model.parameter_source(source);
            geometry(sketch, source, |fields| {
                crate::sketch_values(&parameters, fields, &crate::NullResolver, "")
            })
        }
        LineEditScalars::Source => geometry(
            sketch,
            source,
            crate::source_scalar_evaluator(model, source)?,
        ),
    }
}

fn require_unconstrained(sketch: &Sketch, key: &str) -> Result<(), String> {
    if let Some(relation) = sketch.constraints.iter().find(|relation| {
        relation.refs.iter().any(|reference| {
            reference == key
                || reference
                    .split_once('.')
                    .is_some_and(|(drawing, _)| drawing == key)
        })
    }) {
        return Err(format!(
            "Remove constraint {} before editing this line.",
            relation.id
        ));
    }
    Ok(())
}

// A directional snap is a source link. If its anchor goes away or moves during
// an edit, keep the surviving line's endpoint exactly where it was.
fn fixed_links(
    model: &Model,
    sketch: &Sketch,
    source: &str,
    scalars: LineEditScalars,
    skip: impl Fn(usize) -> bool,
    affected: impl Fn(&LineEnd) -> bool,
) -> Result<Vec<(Range<usize>, String)>, String> {
    let mut links = Vec::new();
    for (i, drawing) in sketch.drawings.iter().enumerate() {
        if let Drawing::Line {
            ends, end_spans, ..
        } = drawing
            && !skip(i)
        {
            for j in 0..2 {
                if affected(&ends[j]) {
                    require_unconstrained(sketch, &sketch.keys[i])?;
                    links.push((i, j, end_spans[j].clone()));
                }
            }
        }
    }
    if links.is_empty() {
        return Ok(Vec::new());
    }
    let before = sketch_geometry(model, sketch, source, scalars)?;
    links
        .into_iter()
        .map(|(i, j, span)| {
            let (_, points) = before
                .outlines
                .get(i)
                .ok_or("Cannot locate the snapped line.")?;
            let [x, y] = *points.get(j).ok_or("Cannot locate the snapped endpoint.")?;
            Ok((span, format!("[{x},{y}]")))
        })
        .collect()
}

fn preserve_extrusions(
    model: &Model,
    sketch: &Sketch,
    source: &str,
    range: &Range<usize>,
    text: &str,
    scalars: LineEditScalars,
) -> Result<(), String> {
    let mut uses = model
        .features
        .iter()
        .filter_map(|step| match &step.geometry {
            Geometry::Extrude {
                sketch: id, face, ..
            } if id == &sketch.item.id => Some((step, face)),
            _ => None,
        })
        .peekable();
    if uses.peek().is_none() && sketch.constraints.is_empty() {
        return Ok(());
    }
    let mut candidate = source.to_owned();
    candidate.replace_range(range.clone(), text);
    let next = super::super::read(&candidate)?;
    let changed = next
        .sketch(&sketch.item.id)
        .ok_or("The sketch still drives an extrusion.")?;
    let after = sketch_geometry(&next, changed, &candidate, scalars)?;
    if uses.peek().is_none() {
        return Ok(());
    }
    let before = sketch_geometry(model, sketch, source, scalars)?;
    for (step, face) in uses {
        let paths = |g: &SketchGeometry, s: &Sketch| {
            if let Some((_, boundary)) = face {
                g.topology.as_ref().ok()?.resolve(boundary).ok()
            } else {
                Some(vec![g.outlines.get(s.single_profile()?)?.1.clone()])
            }
        };
        let unchanged = paths(&before, sketch)
            .zip(paths(&after, changed))
            .is_some_and(|(a, b)| {
                a.len() == b.len()
                    && a.iter().zip(&b).all(|(a, b)| {
                        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(*a, *b))
                    })
            });
        if !unchanged {
            return Err(format!(
                "Editing these lines would change the boundary used by {}.",
                step.binding
            ));
        }
    }
    Ok(())
}

pub fn delete_lines(
    model: &Model,
    sketch_id: &str,
    source: &str,
    selected: &BTreeSet<String>,
) -> Result<(Range<usize>, String), String> {
    delete_lines_with(
        model,
        sketch_id,
        source,
        selected,
        LineEditScalars::OpenScad,
    )
}

pub fn delete_lines_with(
    model: &Model,
    sketch_id: &str,
    source: &str,
    selected: &BTreeSet<String>,
    scalars: LineEditScalars,
) -> Result<(Range<usize>, String), String> {
    let sketch = model
        .sketch(sketch_id)
        .ok_or("Sketch is no longer available.")?;
    let removed = |i: usize| selected.contains(&sketch.keys[i]);
    if selected.is_empty()
        || selected.iter().any(|key| {
            sketch
                .keys
                .iter()
                .position(|k| k == key)
                .is_none_or(|i| !matches!(sketch.drawings[i], Drawing::Line { .. }))
        })
    {
        return Err("Select existing sketch lines to delete.".into());
    }
    for key in selected {
        require_unconstrained(sketch, key)?;
    }
    let removed_edge = |edge: &str| {
        edge.strip_suffix(".line")
            .is_some_and(|key| selected.contains(key))
    };
    let fixed = fixed_links(model, sketch, source, scalars, removed, |end| match end {
        LineEnd::OnEdge { edge, .. } => removed_edge(edge),
        LineEnd::Intersection(edges) => edges.iter().any(|edge| removed_edge(edge)),
        _ => false,
    })?;
    let (range, replacement) = if selected.len() == sketch.keys.len() {
        model.deletion_edit(source, sketch.declaration.clone(), sketch_id)
    } else {
        let (range, keyed) = sketch
            .container
            .as_ref()
            .ok_or("Missing sketch drawings.")?;
        let tokens = super::super::lex(&source[range.clone()]).map_err(|e| e.to_string())?;
        let last = (0..sketch.keys.len()).rfind(|i| !removed(*i)).unwrap();
        let mut edits: Vec<_> = fixed
            .into_iter()
            .map(|(span, value)| (span.start - range.start..span.end - range.start, value))
            .collect();
        for (i, span) in sketch.drawing_spans.iter().enumerate() {
            let start = span.start - range.start;
            let end = span.end - range.start;
            let token = tokens
                .iter()
                .position(|t| t.span.start == start)
                .ok_or("Missing drawing token.")?;
            if removed(i) {
                let start = if *keyed {
                    tokens[token - 2].span.start
                } else {
                    start
                };
                edits.push((start..end, String::new()));
            } else if !keyed {
                edits.push((start..start, format!("{}: ", sketch.keys[i])));
            }
            if (removed(i) || i == last)
                && let Some(comma) = tokens.iter().find(|t| t.span.start >= end)
                && &source[range.start + comma.span.start..range.start + comma.span.end] == ","
            {
                edits.push((comma.span.clone(), String::new()));
            }
        }
        let mut text = source[range.clone()].to_owned();
        edits.sort_by_key(|(span, _)| span.start);
        for (span, value) in edits.into_iter().rev() {
            text.replace_range(span, &value);
        }
        if !keyed {
            let end = text.len();
            text.replace_range(end - 1..end, "}");
            text.replace_range(..1, "{");
        }
        (range.clone(), text)
    };
    preserve_extrusions(model, sketch, source, &range, &replacement, scalars)?;
    let mut candidate = source.to_owned();
    candidate.replace_range(range.clone(), &replacement);
    super::super::read(&candidate)?;
    Ok((range, replacement))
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
        let whole = trim(&topology, 3.).unwrap().unwrap();
        assert!(whole.remove);
        assert_eq!(whole.span, [[0., 0.], [4., 0.]]);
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
    fn trim_freezes_affected_links_and_keeps_links_on_the_untouched_end() {
        let fixture = |t| {
            source(&format!(
                "edge: line({{ from: [0,0], to: [12,0] }}), crossing: line({{ from: [9,-4], to: [9,4] }}), dependent: line({{ from: {{ edge: \"edge.line\", t: {t} }}, to: [0,3] }})"
            ))
        };
        let edit = trim(&topology(&fixture(0.)), 11.).unwrap().unwrap();
        for (t, anchor) in [
            (0., "{ edge: \"edge.line\", t: 0 }"),
            (0.25, "[3,0]"),
            (1., "[12,0]"),
        ] {
            let mut source = fixture(t);
            let m = read(&source).unwrap();
            let (range, value, _) = edit.source_edit(&m, "profile", &source).unwrap();
            source.replace_range(range, &value);
            assert!(
                source.contains(&format!("dependent: line({{ from: {anchor},")),
                "{source}"
            );
            assert_eq!(
                topology(&source).sketch_line("dependent").unwrap()[0],
                [12. * t, 0.]
            );
        }
        let source = fixture(0.).replace(
            " } });",
            ", panel: rectangle({ at: [20,10], size: [10,10] }) } });",
        ) + "\nconst solid = extrude(profile, { distance: 4 });";
        let result = edit.source_edit(&read(&source).unwrap(), "profile", &source);
        assert!(result.is_ok());
    }

    #[test]
    fn deleting_a_snapped_line_keeps_other_endpoints_in_place() {
        let code = source(concat!(
            "edge: line({ from:[0,0], to:[12,0] }), ",
            "linked: line({ from:{ edge:\"edge.line\", t:1 }, to:[12,6] })"
        ));
        let m = read(&code).unwrap();
        let selection = BTreeSet::from(["edge".into()]);
        let (range, value) = delete_lines(&m, "profile", &code, &selection).unwrap();
        let mut candidate = code.clone();
        candidate.replace_range(range.clone(), &value);
        let before = topology(&code);
        assert_eq!(
            topology(&candidate).sketch_line("linked"),
            before.sketch_line("linked")
        );
        assert!(topology(&candidate).sketch_line("edge").is_none());
        let trim = trim(&before, 5.).unwrap().unwrap();
        assert!(trim.remove);
        assert_eq!(
            trim.source_edit(&m, "profile", &code).unwrap(),
            (range, value, false)
        );
    }

    #[test]
    fn trims_a_line_through_an_extruded_slot_and_deletes_unused_lines() {
        let slot = "slot_a: slot({ at:[0,0], width:4, length:12, angle:90 })";
        let topo = topology(&source(slot));
        let paths = topo
            .boundary(&BTreeSet::from([topo.face_at([0., 0.]).unwrap()]))
            .unwrap();
        let code = source(&format!(
            "{slot}, cross: line({{ from:[-10,0], to:[10,0] }}), spare: line({{ from:[-10,8], to:[10,8] }})"
        )) + &format!(
            "\nconst body = extrude({}, {{ distance:4 }});",
            selection_source("profile", &paths)
        );
        let m = read(&code).unwrap();
        let edit = trim(&topology(&code), 0.).unwrap().unwrap();
        assert!(near(edit.span[0], [-2., 0.]) && near(edit.span[1], [2., 0.]));
        let (range, value, _) = edit.source_edit(&m, "profile", &code).unwrap();
        let mut trimmed = code.clone();
        trimmed.replace_range(range, &value);
        assert!(topology(&trimmed).sketch_line("line_1").is_some());

        let lines = BTreeSet::from(["cross".into(), "spare".into()]);
        let (range, value) = delete_lines(&m, "profile", &code, &lines).unwrap();
        let mut deleted = code.clone();
        deleted.replace_range(range, &value);
        assert_eq!(
            read(&deleted).unwrap().sketch("profile").unwrap().keys,
            ["slot_a"]
        );
        let solid = |source| {
            crate::render_model(source, None)
                .result
                .unwrap()
                .mesh
                .triangle_count()
        };
        assert!(solid(&code) > 0);
        assert_eq!(solid(&code), solid(&trimmed));
        assert_eq!(solid(&code), solid(&deleted));
    }

    #[test]
    fn deletion_cannot_break_a_selected_extrusion_boundary() {
        let code = source(concat!(
            "edge: line({ from:[-6,0], to:[6,0] }), ",
            "panel: rectangle({ at:[-4,-4], size:[8,8] })"
        ));
        let topology = topology(&code);
        let face = topology.face_at([0., 2.]).unwrap();
        let paths = topology.boundary(&BTreeSet::from([face])).unwrap();
        let code = code
            + &format!(
                "\nconst body = extrude({}, {{ distance:4 }});",
                selection_source("profile", &paths)
            );
        let result = delete_lines(
            &read(&code).unwrap(),
            "profile",
            &code,
            &BTreeSet::from(["edge".into()]),
        );
        assert!(result.unwrap_err().contains("boundary used by body"));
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
        let selected = BTreeSet::from(["edge".into()]);
        let deletion = delete_lines(&read(&source).unwrap(), "profile", &source, &selected);
        assert!(deletion.unwrap_err().contains("constraint anchor"));
    }
}
