use super::*;
use model::sketch_constraints::{Kind, Operand, Relation, applicable, operands};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Controls {
    pub active: bool,
    pub draft: Option<Draft>,
    selected: Vec<String>,
    inspected: Option<String>,
    error: Option<String>,
}

pub(super) struct Draft {
    relation: Option<String>,
    kind: Kind,
    value: TextEdit,
}

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::OffsetX => "Horizontal offset",
        Kind::OffsetY => "Vertical offset",
        Kind::Fixed => "Fixed",
        Kind::Coincident => "Coincident",
        Kind::Horizontal => "Horizontal",
        Kind::Vertical => "Vertical",
        Kind::Parallel => "Parallel",
        Kind::Perpendicular => "Perpendicular",
        Kind::Concentric => "Concentric",
        Kind::Equal => "Equal",
        Kind::Tangent => "Tangent",
        Kind::Length => "Length",
        Kind::Radius => "Radius",
    }
}

fn field_edit(
    source: &str,
    sketch: &model::Sketch,
    edited: Option<&str>,
    kind: Kind,
    refs: &[String],
    value: Option<&str>,
    fixed_at: Option<[f64; 2]>,
) -> Result<(Range<usize>, String), String> {
    let value = value.map(str::trim);
    if kind.dimension() && value.is_none_or(str::is_empty) {
        return Err("Enter a dimension or an expression".into());
    }
    let args = format!("{refs:?}");
    let dimension = value.map_or_else(String::new, |v| format!(", value: {v}"));
    let anchor = fixed_at.map_or_else(String::new, |p| format!(", at: {p:?}"));
    let expr = format!("{}({{ refs: {args}{dimension}{anchor} }})", kind.name());
    if let Some(id) = edited {
        let r = sketch
            .constraints
            .iter()
            .find(|r| r.id == id)
            .ok_or("Missing constraint")?;
        let span = r.value.clone().ok_or("This constraint has no dimension")?;
        return Ok((span, value.ok_or("Enter a dimension")?.into()));
    }
    let id = (1..)
        .map(|i| format!("constraint_{i}"))
        .find(|id| !sketch.constraints.iter().any(|r| r.id == *id))
        .unwrap();
    let field = format!("{id}: {expr}");
    if let Some(span) = &sketch.constraint_span {
        let end = sketch
            .constraints
            .last()
            .map_or(span.start + 1, |r| r.span.end);
        let separator = if sketch.constraints.is_empty() {
            ""
        } else {
            ", "
        };
        Ok((end..end, format!("{separator}{field}")))
    } else {
        let property = format!(", constraints: {{ {field} }}");
        match &sketch.container {
            Some((span, true)) => Ok((span.end..span.end, property)),
            Some((_, false)) => {
                let (range, mut text) = sketch_faces::keyed_edit(sketch, source, None)
                    .ok_or("Cannot key sketch drawings")?;
                text.push_str(&property);
                Ok((range, text))
            }
            None => {
                let span = sketch.drawing_spans[0].clone();
                let body = &source[span.clone()];
                Ok((
                    span,
                    format!("sketch({{ drawings: {{ drawing_1: {body} }}{property} }})"),
                ))
            }
        }
    }
}

fn apply_edit(
    tab: &mut Tab,
    range: Range<usize>,
    replacement: String,
    sketch: &str,
) -> Result<(), String> {
    let edit = &mut tab.document.edit;
    let mut candidate = edit.text.clone();
    candidate.replace_range(range.clone(), &replacement);
    scadence_openscad::check_sketch_constraints(&candidate, sketch)?;
    edit.set_selection(range.start, range.end);
    edit.insert_user(&replacement);
    Ok(())
}

fn edit_relation(
    tab: &mut Tab,
    kind: Kind,
    edited: Option<&str>,
    value: Option<&str>,
) -> Result<(), String> {
    let s = current(tab).ok_or("No active sketch")?;
    let id = s.id.clone().ok_or("Draw something first")?;
    let m = model::read(&tab.document.edit.text)?;
    let sketches = m.sketch(&id).ok_or("Missing sketch")?;
    let fixed_at = if kind == Kind::Fixed {
        Some(
            *sketch_faces::outline(tab, &id)
                .and_then(|outline| outline.topology.as_ref())
                .ok_or("Wait for the current sketch preview")?
                .constraint_paths(s.constraints.selected.first().ok_or("Pick a point")?)
                .first()
                .and_then(|path| path.first())
                .ok_or("Pick a point")?,
        )
    } else {
        None
    };
    let (range, replacement) = field_edit(
        &tab.document.edit.text,
        sketches,
        edited,
        kind,
        &s.constraints.selected,
        value,
        fixed_at,
    )?;
    apply_edit(tab, range, replacement, &id)
}

fn locks_point(relation: &Relation, point: &str) -> bool {
    relation.kind == Kind::Fixed
        && relation
            .refs
            .first()
            .is_some_and(|reference| reference == point)
}

fn remove(tab: &mut Tab, id: &str) -> Result<(), String> {
    remove_matching(tab, |relation| relation.id == id)
}

fn remove_matching(tab: &mut Tab, matches: impl Fn(&Relation) -> bool) -> Result<(), String> {
    let sketch = current(tab)
        .and_then(|s| s.id.clone())
        .ok_or("No active sketch")?;
    let source = &tab.document.edit.text;
    let m = model::read(source)?;
    let model = m.sketch(&sketch).ok_or("Missing sketch")?;
    let span = model.constraint_span.clone().ok_or("No constraints")?;
    let remaining = model
        .constraints
        .iter()
        .filter(|r| !matches(r))
        .map(|r| format!("{}: {}", r.id, &source[r.span.clone()]))
        .collect::<Vec<_>>()
        .join(", ");
    // Removing a relation is also how the user repairs invalid source. The remaining set
    // may still be invalid, so do not require a successful solve for this operation.
    let edit = &mut tab.document.edit;
    edit.set_selection(span.start, span.end);
    edit.insert_user(&format!("{{ {remaining} }}"));
    Ok(())
}

fn finish(state: &mut State, tab_id: crate::tabs::TabId, result: Result<(), String>, tx: &mut Tx) {
    let ok = result.is_ok();
    if let Some(s) = state.tabs.get_mut(tab_id).and_then(current_mut) {
        s.constraints.error = result.err();
        if ok {
            s.constraints.draft = None;
            s.constraints.inspected = None;
        }
    }
    if ok {
        files::sync_title(state, tx);
        tx.focus("preview-surface", false);
    }
}

fn submit(state: &mut State, id: crate::tabs::TabId, tx: &mut Tx) {
    let Some(tab) = state.tabs.get_mut(id) else {
        return;
    };
    let Some(draft) = current(tab).and_then(|s| s.constraints.draft.as_ref()) else {
        return;
    };
    let (kind, relation, value) = (draft.kind, draft.relation.clone(), draft.value.text.clone());
    let result = edit_relation(tab, kind, relation.as_deref(), Some(&value));
    finish(state, id, result, tx);
}

fn measure(tab: &Tab, s: &Sketching, kind: Kind) -> Option<f64> {
    let topo = sketch_faces::outline(tab, s.id.as_deref()?)?
        .topology
        .as_ref()?;
    let a = s.constraints.selected.first()?;
    let points = topo.constraint_paths(a);
    let p = *points.first()?.first()?;
    let q = match kind {
        Kind::Length => *points.first()?.last()?,
        Kind::Radius => *topo
            .constraint_paths(&format!("{a}.center"))
            .first()?
            .first()?,
        Kind::OffsetX | Kind::OffsetY => *topo
            .constraint_paths(s.constraints.selected.get(1)?)
            .first()?
            .first()?,
        _ => return None,
    };
    let [x, y] = slot_delta(p, q);
    Some(match kind {
        Kind::OffsetX => x,
        Kind::OffsetY => y,
        _ => x.hypot(y),
    })
}

fn show_row(kit: &Kit, tab: &Tab, s: &Sketching, r: &Relation) -> El {
    let tab_id = tab.id;
    let id = r.id.clone();
    let refs = r.refs.clone();
    let kind = r.kind;
    let value = r
        .value
        .as_ref()
        .map(|range| tab.document.edit.text[range.clone()].to_owned());
    let summary = value.as_ref().map_or_else(
        || label(kind).to_owned(),
        |v| format!("{}: {v}", label(kind)),
    );
    let inspect = Button::new(summary)
        .on_press(move |state: &mut State, tx: &mut Tx| {
            if let Some(s) = state.tabs.get_mut(tab_id).and_then(current_mut) {
                s.constraints.inspected = Some(id.clone());
                s.constraints.selected = refs.clone();
                s.constraints.error = None;
                s.constraints.draft = value.as_ref().map(|value| Draft {
                    relation: Some(id.clone()),
                    kind,
                    value: TextEdit::new(value.clone()),
                });
                if s.constraints.draft.is_some() {
                    tx.focus("constraint-value", false);
                }
            }
        })
        .build(kit)
        .key(format!("constraint-row-{}", r.id));
    let mut out = row()
        .gap(4.)
        .key(format!("constraint-item-{}", r.id))
        .child(inspect);
    if s.constraints.inspected.as_deref() == Some(r.id.as_str()) {
        let id = r.id.clone();
        out = out.child(
            Button::new("Remove")
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get_mut(tab_id) {
                        let result = remove(tab, &id);
                        finish(state, tab_id, result, tx);
                    }
                })
                .build(kit)
                .key("constraint-remove"),
        );
    }
    out
}

pub(super) fn panel(tab: &Tab, kit: &Kit, s: &Sketching) -> El {
    let tab_id = tab.id;
    let mut out = col().gap(4.).key("sketch-constraints").child(
        Button::new(if s.constraints.active {
            "Exit Constraints"
        } else {
            "Constraints"
        })
        .on_press(move |state: &mut State, tx: &mut Tx| {
            let Some(s) = state.tabs.get_mut(tab_id).and_then(current_mut) else {
                return;
            };
            s.cancel_draft();
            s.tool = None;
            s.constraints = Controls {
                active: !s.constraints.active,
                ..Default::default()
            };
            tx.focus("preview-surface", false);
        })
        .build(kit)
        .key("sketch-constraints-mode"),
    );
    if !s.constraints.active {
        return out;
    }
    let Some(sketch_id) = s.id.as_deref() else {
        return out.child(text("Draw geometry first."));
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return out.child(text("Repair the model in Code."));
    };
    let Some(sketch) = model.sketch(sketch_id) else {
        return out;
    };
    let mut status = String::from("Pick points or curves. Shift picks a pair.");
    if let Some(issue) = tab.preview.step_issues.get(sketch_id) {
        status = issue.message.clone();
    } else if let Some(report) =
        sketch_faces::outline(tab, sketch_id).and_then(|outline| outline.constraints.as_ref())
    {
        status = if report.degrees_of_freedom == 0 {
            "Fully constrained".into()
        } else {
            format!("Under-constrained · {} DOF", report.degrees_of_freedom)
        };
        if !report.redundant.is_empty() {
            status.push_str(&format!(" · Redundant: {}", report.redundant.join(", ")));
        }
    }
    out = out.child(text(status).key("constraint-status"));
    if let Some(error) = &s.constraints.error {
        out = out.child(text(error).key("constraint-error"));
    }
    if !s.constraints.selected.is_empty() {
        out = out.child(text(s.constraints.selected.join(", ")).key("constraint-operands"));
    }
    let available = operands(sketch);
    let selected = s
        .constraints
        .selected
        .iter()
        .filter_map(|key| {
            available
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, kind)| *kind)
        })
        .collect::<Vec<_>>();
    if s.constraints.draft.is_none() {
        let locked = match s.constraints.selected.as_slice() {
            [point] if sketch.constraints.iter().any(|r| locks_point(r, point)) => Some(point),
            _ => None,
        };
        if let Some(point) = locked {
            let point = point.clone();
            out = out.child(
                Button::new("Unlock")
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if let Some(tab) = state.tabs.get_mut(tab_id) {
                            let result = remove_matching(tab, |r| locks_point(r, &point));
                            finish(state, tab_id, result, tx);
                        }
                    })
                    .build(kit)
                    .key("constraint-unlock"),
            );
        }
        let mut actions = row().gap(3.).key("constraint-actions-0");
        for (i, kind) in Kind::ALL
            .into_iter()
            .filter(|kind| {
                applicable(*kind, &selected) && (locked.is_none() || *kind != Kind::Fixed)
            })
            .enumerate()
        {
            if i > 0 && i % 2 == 0 {
                out = out.child(actions);
                actions = row().gap(3.).key(format!("constraint-actions-{i}"));
            }
            actions = actions.child(
                Button::new(if kind == Kind::Fixed {
                    "Lock"
                } else {
                    label(kind)
                })
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    let Some(tab) = state.tabs.get_mut(tab_id) else {
                        return;
                    };
                    if kind.dimension() {
                        let n = current(tab)
                            .and_then(|s| measure(tab, s, kind))
                            .map(|n| (n * 1e8).round() / 1e8)
                            .unwrap_or(0.);
                        let s = current_mut(tab).unwrap();
                        s.constraints.draft = Some(Draft {
                            relation: None,
                            kind,
                            value: TextEdit::new(n.to_string()),
                        });
                        tx.focus("constraint-value", false);
                    } else {
                        let result = edit_relation(tab, kind, None, None);
                        finish(state, tab_id, result, tx);
                    }
                })
                .build(kit)
                .key(format!("add-constraint-{}", kind.name())),
            );
        }
        out = out.child(actions);
    } else if let Some(draft) = &s.constraints.draft {
        out = out.child(
            row()
                .key("constraint-dimension-draft")
                .gap(4.)
                .child(
                    TextInput::new(&draft.value)
                        .label(label(draft.kind))
                        .on_edit_opt(move |state: &mut State| {
                            Some(
                                &mut current_mut(state.tabs.get_mut(tab_id)?)?
                                    .constraints
                                    .draft
                                    .as_mut()?
                                    .value,
                            )
                        })
                        .on_submit(move |state: &mut State, tx: &mut Tx| submit(state, tab_id, tx))
                        .build(kit)
                        .w(112.)
                        .key("constraint-value"),
                )
                .child(
                    Button::new("Apply")
                        .on_press(move |state: &mut State, tx: &mut Tx| submit(state, tab_id, tx))
                        .build(kit)
                        .key("constraint-apply"),
                ),
        );
    }
    if !sketch.constraints.is_empty() {
        let mut rows = col().gap(2.).key("constraint-list");
        for r in &sketch.constraints {
            rows = rows.child(show_row(kit, tab, s, r));
        }
        out = out.child(
            col()
                .key("constraint-list-scroll")
                .w(180.)
                .h(144.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows),
        );
    }
    out
}

pub(super) fn pick(tab: &mut Tab, screen: [f32; 2], size: [f32; 2]) {
    let Some(s) = current(tab) else {
        return;
    };
    let Some(sketch_id) = &s.id else {
        return;
    };
    let Ok(m) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some(sketch) = m.sketch(sketch_id) else {
        return;
    };
    let Some(outline) = sketch_faces::outline(tab, sketch_id) else {
        return;
    };
    let Some(topology) = &outline.topology else {
        return;
    };
    let projection = Projection::current(tab, size);
    let screen_point = |p| projection.screen(s.plane.world(p));
    let dist = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut hits = Vec::new();
    for (name, kind) in operands(sketch) {
        for path in topology.constraint_paths(&name) {
            let distance = if kind == Operand::Point {
                dist(screen_point(path[0]), screen) - 2.
            } else {
                path.windows(2)
                    .map(|line| {
                        let [a, b] = [screen_point(line[0]), screen_point(line[1])];
                        let d = [b[0] - a[0], b[1] - a[1]];
                        let n = d[0] * d[0] + d[1] * d[1];
                        let t = if n > 0. {
                            ((screen[0] - a[0]) * d[0] + (screen[1] - a[1]) * d[1]) / n
                        } else {
                            0.
                        }
                        .clamp(0., 1.);
                        dist([a[0] + t * d[0], a[1] + t * d[1]], screen)
                    })
                    .fold(f32::INFINITY, f32::min)
            };
            if distance <= 8. {
                hits.push((name.clone(), kind, distance));
            }
        }
    }
    hits.sort_by(|a, b| a.2.total_cmp(&b.2));
    // Pick the other endpoint at a shared corner on Shift-click, not the same
    // endpoint twice and not a curve that happens to pass through the corner.
    let hit = hits.first().map(|first| {
        if s.shift && s.constraints.selected.len() == 1 && s.constraints.selected.contains(&first.0)
        {
            hits.iter()
                .find(|candidate| {
                    candidate.0 != first.0 && candidate.1 == first.1 && candidate.2 <= first.2 + 1.5
                })
                .unwrap_or(first)
        } else {
            first
        }
    });
    let s = current_mut(tab).unwrap();
    s.constraints.error = None;
    s.constraints.draft = None;
    s.constraints.inspected = None;
    if !s.shift {
        s.constraints.selected.clear();
    }
    if let Some((name, _, _)) = hit {
        if let Some(index) = s.constraints.selected.iter().position(|key| key == name) {
            s.constraints.selected.remove(index);
        } else if s.constraints.selected.len() < 2 {
            s.constraints.selected.push(name.clone());
        }
    }
}

/// Fixed points remain visible even before entering Constraints mode.
pub fn markers(tab: &Tab, kit: &Kit, size: [f32; 2]) -> Option<El> {
    let s = current(tab)?;
    let outline = sketch_faces::outline(tab, s.id.as_deref()?)?;
    if outline.locked_points.is_empty() {
        return None;
    }
    let tab_id = tab.id;
    let projection = Projection::current(tab, size);
    let interactive = s.constraints.active || matches!(s.tool, Some(Tool::Select) | None);
    // These are projected viewport coordinates, not animated UI layout.
    let mut layer = col()
        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
        .transition(rune::Transition::none())
        .key("sketch-locked-points");
    for (point, local) in &outline.locked_points {
        let [x, y] = projection.screen(outline.plane.world(*local));
        if !(x >= 0. && x < size[0] && y >= 0. && y < size[1]) {
            continue;
        }
        let selected = s.constraints.active && s.constraints.selected.contains(point);
        let color = if selected {
            sketch_faces::HIGHLIGHT_INK
        } else {
            Color::srgb(0x5bdd78)
        };
        let dot = row()
            .size(20., 20.)
            .items_center()
            .justify_center()
            .pin(Some(x - 10.), Some(y - 10.), None, None)
            .frame_motion(rune::Anim::INSTANT)
            .transition(rune::Transition::none())
            .key(format!("constraint-fixed-point-{point}"))
            .child(
                row()
                    .size(8., 8.)
                    .radius(4.)
                    .border(1.5, color)
                    .fill(kit.c.layer_01),
            );
        let dot = if interactive {
            let reference = point.clone();
            dot.role("button")
                .label(format!("Locked point {point}"))
                .focusable(true)
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    let Some(tab) = state.tabs.get_mut(tab_id) else {
                        return;
                    };
                    let Some(s) = current_mut(tab) else { return };
                    if s.constraints.active && tx.mods().shift {
                        s.shift = true;
                        pick(tab, [x, y], size);
                    } else {
                        s.cancel_draft();
                        s.tool = None;
                        s.constraints = Controls {
                            active: true,
                            selected: vec![reference.clone()],
                            ..Default::default()
                        };
                    }
                    tx.focus("preview-surface", false);
                })
        } else {
            dot.inert()
        };
        layer = layer.child(dot);
        if selected {
            let ink = kit.c.text_base;
            let lock = Shape::new()
                .stroke(
                    vec![[4., 7.], [4., 4.], [5., 2.], [9., 2.], [10., 4.], [10., 7.]],
                    1.4,
                    ink,
                )
                .fill(vec![[2.5, 6.5], [11.5, 6.5], [11.5, 13.], [2.5, 13.]], ink);
            layer = layer.child(
                row()
                    .size(18., 18.)
                    .items_center()
                    .justify_center()
                    .radius(4.)
                    .fill(kit.c.layer_01)
                    .key(format!("constraint-lock-icon-{point}"))
                    .pin(Some(x + 7.), Some(y + 7.), None, None)
                    .frame_motion(rune::Anim::INSTANT)
                    .transition(rune::Transition::none())
                    .child(canvas(lock).size(14., 14.))
                    .inert(),
            );
        }
    }
    Some(layer)
}

pub(super) fn paint(
    tab: &Tab,
    s: &Sketching,
    mut shape: Shape,
    projection: Projection,
    color: Color,
) -> Shape {
    if !s.constraints.active {
        return shape;
    }
    let Some(topo) =
        s.id.as_deref()
            .and_then(|id| sketch_faces::outline(tab, id))
            .and_then(|outline| outline.topology.as_ref())
    else {
        return shape;
    };
    for r in &s.constraints.selected {
        for path in topo.constraint_paths(r) {
            let path = path
                .into_iter()
                .map(|p| projection.screen(s.plane.world(p)))
                .collect::<Vec<_>>();
            if let [[x, y]] = path.as_slice() {
                shape = shape
                    .stroke(vec![[x - 5., *y], [x + 5., *y]], 2., color)
                    .stroke(vec![[*x, y - 5.], [*x, y + 5.]], 2., color);
            } else {
                shape = shape.stroke(path, 2.1, color);
            }
        }
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keyed_constraints_without_touching_other_source() {
        let mut source = "// scadence-model:1\nconst r=4;\nconst sketch1=sketch({drawings:[circle({at:[0,0],radius:3})]});\n".to_owned();
        let model = model::read(&source).unwrap();
        let (range, text) = field_edit(
            &source,
            model.sketch("sketch1").unwrap(),
            None,
            Kind::Radius,
            &["drawing_1".into()],
            Some("r * 2"),
            None,
        )
        .unwrap();
        source.replace_range(range, &text);
        assert!(source.contains("drawing_1: circle"));
        assert!(source.contains("refs: [\"drawing_1\"], value: r * 2"));
        scadence_openscad::check_sketch_constraints(&source, "sketch1").unwrap();
        let model = model::read(&source).unwrap();
        let (range, text) = field_edit(
            &source,
            model.sketch("sketch1").unwrap(),
            Some("constraint_1"),
            Kind::Radius,
            &[],
            Some("r + 6"),
            None,
        )
        .unwrap();
        source.replace_range(range, &text);
        assert!(source.contains("constraint_1: radius({ refs: [\"drawing_1\"], value: r + 6 })"));
        assert!(source.contains("const r=4;"));
    }
}
