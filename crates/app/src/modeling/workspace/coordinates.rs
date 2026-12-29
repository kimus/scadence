use super::*;

#[derive(Clone, Copy)]
enum Constraint {
    Free,
    Axis { anchor: [f64; 2], moving: usize },
    Square { center: [f64; 2] },
}

impl Constraint {
    fn new(tool: Tool, anchor: Option<[f64; 2]>, raw: [f64; 2], shift: bool) -> Self {
        let Some(anchor) = anchor.filter(|_| shift) else {
            return Self::Free;
        };
        match tool {
            Tool::Line | Tool::FreeLine | Tool::Slot | Tool::Circle | Tool::Arc => Self::Axis {
                anchor,
                moving: usize::from((raw[1] - anchor[1]).abs() > (raw[0] - anchor[0]).abs()),
            },
            Tool::Rectangle => Self::Square { center: anchor },
            Tool::Select | Tool::Edit(_) => Self::Free,
        }
    }

    fn accepts(self, [x, y]: [f64; 2]) -> bool {
        match self {
            Self::Free => true,
            Self::Axis { anchor, moving } => ([x, y][1 - moving] - anchor[1 - moving]).abs() < 1e-8,
            Self::Square { center: [u, v] } => ((x - u).abs() - (y - v).abs()).abs() < 1e-8,
        }
    }

    fn place(self, raw: [f64; 2], grid: Option<f64>) -> [f64; 2] {
        let quantize = |n: f64| snapping::quantize(n, grid.unwrap_or(0.01));
        match self {
            Self::Free => raw.map(quantize),
            Self::Axis { mut anchor, moving } => {
                anchor[moving] += quantize(raw[moving] - anchor[moving]);
                anchor
            }
            Self::Square { center } => {
                let delta = [raw[0] - center[0], raw[1] - center[1]];
                let half = quantize(delta[0].abs().max(delta[1].abs()));
                [0, 1].map(|i| center[i] + half.copysign(delta[i]))
            }
        }
    }
}

// Use the dominant axis to snap along the edge without rounding off it.
fn grid_on_edge([a, b]: [[f64; 2]; 2], point: [f64; 2], step: f64) -> Option<(f64, [f64; 2])> {
    let d = slot_delta(a, b);
    let axis = usize::from(d[1].abs() > d[0].abs());
    if d[axis] == 0. {
        return None;
    }
    let grid = snapping::quantize(point[axis], step);
    let t = ((grid - a[axis]) / d[axis]).clamp(0., 1.);
    Some((t, std::array::from_fn(|i| a[i] + t * d[i])))
}

// Round the readout, not the geometry or the value in an exact-entry field.
pub(super) fn display(n: f64) -> String {
    let label = format!("{n:.8}");
    if n != 0. && n.abs() < 1e-8 {
        n.to_string()
    } else {
        label.trim_end_matches('0').trim_end_matches('.').into()
    }
}

pub(super) fn point(
    tab: &Tab,
    sketch: &Sketching,
    screen: [f32; 2],
    size: [f32; 2],
) -> Option<Point> {
    let tool = sketch.tool?;
    let projection = Projection::current(tab, size);
    let plane = plane(tab);
    let world_origin = plane.origin;
    let raw = projection.on_sketch(screen, plane)?;
    let anchor = sketch.start.as_ref().map(|p| p.local);
    let constraint = Constraint::new(
        tool,
        anchor,
        raw,
        sketch.shift && sketch.slot_axis.is_none(),
    );
    let fixed = |local @ [a, b]: [f64; 2]| Point {
        local,
        world: plane.world(local),
        source: format!("[{a},{b}]"),
        kind: None,
        feedback: None,
    };
    let topology = sketch
        .id
        .as_deref()
        .and_then(|id| sketch_faces::outline(tab, id))
        .and_then(|outline| outline.topology.as_ref());
    let units = projection.world_per_pixel(plane.world(raw));
    if !tab.model_ui.snap_disabled {
        let distance = |world| {
            let [a, b] = projection.screen(world);
            (a - screen[0]).hypot(b - screen[1])
        };
        let origin_distance = if constraint.accepts([0.; 2]) {
            distance(world_origin)
        } else {
            f32::INFINITY
        };
        let outline = sketch
            .id
            .as_deref()
            .and_then(|id| sketch_faces::outline(tab, id));
        if let Some((site, world)) =
            outline.and_then(|o| snapping::pick(o, projection, screen, |p| constraint.accepts(p)))
            && distance(world) < origin_distance
        {
            let mut p = fixed(site.point);
            if tool == Tool::Line {
                p.source = site.source.clone();
            }
            p.world = world;
            p.kind = Some(site.kind);
            return Some(p);
        }
        if origin_distance <= 7. {
            return Some(fixed([0.; 2]));
        }
    }
    let guide_snap = if tab.model_ui.guides_on && sketch.guides.valid(tab.render_revision()) {
        sketch.guides.snap(
            raw,
            units,
            |p| constraint.accepts(p),
            topology
                .into_iter()
                .flat_map(|t| t.straight_edges().map(|(_, span)| span)),
        )
    } else {
        None
    };
    let guided = |snap: guides::Snap| {
        let mut p = fixed(snap.point);
        p.kind = snap.crossing.then_some(model::face::SnapKind::Intersection);
        p.feedback = Some(EdgeFeedback::Guides(snap.guides));
        p
    };
    if guide_snap.as_ref().is_some_and(|s| s.crossing) {
        return guide_snap.map(guided);
    }
    let grid = snapping::grid_step(tab);
    if !tab.model_ui.snap_disabled
        && let Some(topology) = topology
        && let Some((edge, t, xy)) = topology.snap(raw, 7. * units)
        && constraint.accepts(xy)
    {
        let span = topology
            .straight_edges()
            .find_map(|(key, span)| (key == edge).then_some(span));
        let (t, xy) = grid
            .filter(|_| matches!(tool, Tool::Line | Tool::FreeLine))
            .zip(span)
            .and_then(|(step, span)| grid_on_edge(span, xy, step))
            .filter(|(_, point)| constraint.accepts(*point))
            .unwrap_or((t, xy));
        let mut p = fixed(xy);
        if tool == Tool::Line {
            p.source = format!("{{ edge: {edge:?}, t: {t:.10} }}");
        }
        p.feedback = span.map(|span| EdgeFeedback::Edge(span.map(|p| plane.world(p))));
        return Some(p);
    }
    if let Some(snap) = guide_snap {
        return Some(guided(snap));
    }
    Some(fixed(constraint.place(raw, grid)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_on_edge_preserves_the_edge_direction_and_stays_within_its_ends() {
        let [a, b] = [[0.5, -1.], [10.5, 4.]];
        let (t, point) = grid_on_edge([a, b], [3.6, 0.55], 2.).unwrap();
        assert_eq!((t, point), (0.35, [4., 0.75]));
        assert_eq!(grid_on_edge([b, a], [3.6, 0.55], 2.), Some((0.65, point)));
        assert_eq!(
            grid_on_edge([[11., 1.], [11., 5.]], [11., 1.1], 5.),
            Some((0., [11., 1.]))
        );
    }

    #[test]
    fn shift_preserves_an_off_grid_anchor_and_rounds_only_the_free_dimension() {
        let anchor = Some([1.25, 3.5]);
        let raw = [13., 7.];
        let line = Constraint::new(Tool::Line, anchor, raw, true);
        assert_eq!(line.place(raw, Some(10.)), [11.25, 3.5]);
        assert!(!line.accepts([11.25, 3.7]));
        assert!(line.accepts([21.25, 3.5]));
        let vertical = Constraint::new(Tool::Line, anchor, [-1., -18.], true);
        assert_eq!(vertical.place([-1., -18.], Some(10.)), [1.25, -16.5]);
        let square = Constraint::new(Tool::Rectangle, anchor, raw, true);
        assert_eq!(square.place(raw, Some(10.)), [11.25, 13.5]);
        assert!(!square.accepts([11.25, 13.]));
        assert_eq!(
            Constraint::new(Tool::Rectangle, anchor, raw, false).place(raw, Some(10.)),
            [10., 10.]
        );
    }
}
