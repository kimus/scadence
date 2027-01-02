use std::ops::Range;

use super::*;

fn scalars() -> model::face::LineEditScalars {
    if crate::solidcraft::preferred() {
        model::face::LineEditScalars::Source
    } else {
        model::face::LineEditScalars::OpenScad
    }
}

pub(super) struct Preview {
    revision: crate::tabs::RenderRevision,
    span: [[f64; 2]; 2],
    range: Range<usize>,
    replacement: String,
    replaces_expression: bool,
    removes_line: bool,
    removes_sketch: bool,
}

pub(super) fn preview(
    tab: &Tab,
    sketch: &Sketching,
    mode: LineEditMode,
    screen: [f32; 2],
    size: [f32; 2],
) -> Option<Result<Preview, String>> {
    let id = sketch.id.as_deref()?;
    let outline = sketch_faces::outline(tab, id)?;
    let topology = outline.topology.as_ref()?;
    let projection = Projection::current(tab, size);
    let pick = projection.on_sketch(screen, outline.plane)?;
    let units = projection.world_per_pixel(outline.plane.world(pick));
    topology
        .line_edit(pick, 7. * units, mode)
        .transpose()
        .map(|edit| {
            let edit = edit?;
            let source = &tab.document.edit.text;
            let model = model::read(source)?;
            let (range, replacement, replaces_expression) =
                edit.source_edit_with(&model, id, source, scalars())?;
            Ok(Preview {
                revision: tab.render_revision(),
                span: edit.span,
                range,
                replacement,
                replaces_expression,
                removes_line: edit.remove,
                removes_sketch: edit.remove && model.sketch(id).is_some_and(|s| s.keys.len() == 1),
            })
        })
}

pub(super) fn select(tab: &mut Tab, screen: [f32; 2], size: [f32; 2]) {
    let picked = (|| {
        let sketch = current(tab)?;
        let outline = sketch_faces::outline(tab, sketch.id.as_deref()?)?;
        let projection = Projection::current(tab, size);
        let pick = projection.on_sketch(screen, outline.plane)?;
        let units = projection.world_per_pixel(outline.plane.world(pick));
        let (edge, _, _) = outline.topology.as_ref()?.snap(pick, 7. * units)?;
        Some(edge.strip_suffix(".line")?.to_owned())
    })();
    let Some(s) = current_mut(tab) else { return };
    s.line_edit = None;
    if !s.shift {
        s.selected_lines.clear();
    }
    if let Some(key) = picked
        && !s.selected_lines.remove(&key)
    {
        s.selected_lines.insert(key);
    }
}

pub(super) fn delete(tab: &mut Tab) {
    let change = (|| {
        let s = current(tab).ok_or("No active sketch.")?;
        let id = s.id.as_deref().ok_or("No active sketch.")?;
        let source = &tab.document.edit.text;
        let model = model::read(source)?;
        let (range, replacement) =
            model::face::delete_lines_with(&model, id, source, &s.selected_lines, scalars())?;
        let empty = model
            .sketch(id)
            .is_some_and(|sketch| sketch.keys.len() == s.selected_lines.len());
        Ok::<_, String>((range, replacement, empty))
    })();
    match change {
        Ok((range, replacement, empty)) => {
            let edit = &mut tab.document.edit;
            edit.undo_group(|edit| {
                edit.set_selection(range.start, range.end);
                edit.insert_user(&replacement);
            });
            if let Some(s) = current_mut(tab) {
                s.selected_lines.clear();
                s.line_edit = None;
                if empty {
                    s.id = None;
                }
            }
        }
        Err(message) => {
            if let Some(s) = current_mut(tab) {
                s.line_edit = Some(Err(message));
            }
        }
    }
}

pub(super) fn commit(tab: &mut Tab) -> bool {
    let revision = tab.render_revision();
    let Some(s) = current_mut(tab) else {
        return false;
    };
    if !matches!(&s.line_edit, Some(Ok(preview)) if preview.revision == revision) {
        return false;
    }
    let Some(Ok(preview)) = s.line_edit.take() else {
        unreachable!()
    };
    let mut candidate = tab.document.edit.text.clone();
    candidate.replace_range(preview.range.clone(), &preview.replacement);
    if let Err(message) = model::read(&candidate) {
        current_mut(tab).unwrap().line_edit = Some(Err(message));
        return false;
    }
    let edit = &mut tab.document.edit;
    edit.undo_group(|edit| {
        edit.set_selection(preview.range.start, preview.range.end);
        edit.insert_user(&preview.replacement);
    });
    if preview.removes_sketch {
        current_mut(tab).unwrap().id = None;
    }
    true
}

pub(super) fn hint<'a>(tab: &Tab, s: &'a Sketching, mode: LineEditMode) -> &'a str {
    match &s.line_edit {
        Some(Ok(p)) if p.revision == tab.render_revision() => {
            match (mode, p.removes_line, p.replaces_expression) {
                (_, true, _) => {
                    "Click to delete this line. Any linked endpoints stay where they are."
                }
                (LineEditMode::Trim, false, false) => "Click to trim the highlighted span.",
                (LineEditMode::Extend, false, false) => "Click to add the highlighted span.",
                (LineEditMode::Trim, false, true) => {
                    "Click to trim. Affected links or endpoint expressions become fixed points."
                }
                (LineEditMode::Extend, false, true) => {
                    "Click to extend. Affected links or endpoint expressions become fixed points."
                }
            }
        }
        Some(Err(message)) => message,
        _ => match mode {
            LineEditMode::Trim => "Hover the part of a line you want to trim.",
            LineEditMode::Extend => "Hover near the end of a line to extend it.",
        },
    }
}

pub(super) fn paint(
    tab: &Tab,
    s: &Sketching,
    mode: LineEditMode,
    shape: Shape,
    projection: Projection,
) -> Shape {
    let Some(Ok(preview)) = s.line_edit.as_ref().filter(|p| {
        p.as_ref()
            .is_ok_and(|p| p.revision == tab.render_revision())
    }) else {
        return shape;
    };
    let p = plane(tab);
    let points = preview.span.map(|xy| projection.screen(p.world(xy)));
    let ink = match mode {
        LineEditMode::Trim => Color::srgb(0xe27469),
        LineEditMode::Extend => Color::srgb(0xf49a48),
    };
    shape.stroke(points.to_vec(), 3., ink)
}
