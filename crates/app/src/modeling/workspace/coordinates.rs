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
            Tool::Line | Tool::Slot => Self::Axis {
                anchor,
                moving: usize::from((raw[1] - anchor[1]).abs() > (raw[0] - anchor[0]).abs()),
            },
            Tool::Rectangle => Self::Square { center: anchor },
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
        if let Some(topology) = topology
            && let Some((edge, t, xy)) = topology.snap(raw, 7. * units)
            && constraint.accepts(xy)
        {
            let mut p = fixed(xy);
            if tool == Tool::Line {
                p.source = format!("{{ edge: {edge:?}, t: {t:.10} }}");
            }
            p.feedback =
                topology
                    .straight_edges()
                    .find(|(key, _)| *key == edge)
                    .map(|(_, span)| EdgeFeedback {
                        span: span.map(|p| plane.world(p)),
                        extension: false,
                    });
            return Some(p);
        }
    }
    if tab.model_ui.guides_on
        && let Some(topology) = topology
        && let Some((xy, span, _)) = topology
            .straight_edges()
            .filter_map(|(_, span)| extension(raw, span, 80. * units))
            .filter(|(xy, _, near)| *near <= 7. * units && constraint.accepts(*xy))
            .min_by(|a, b| a.2.total_cmp(&b.2))
    {
        let mut p = fixed(xy);
        p.feedback = Some(EdgeFeedback {
            span: span.map(|p| plane.world(p)),
            extension: true,
        });
        return Some(p);
    }
    let grid = (!tab.model_ui.grid_snap_disabled).then(|| crate::preview::sketch_grid_step(tab));
    Some(fixed(constraint.place(raw, grid)))
}

fn extension(
    point: [f64; 2],
    [a, b]: [[f64; 2]; 2],
    limit: f64,
) -> Option<([f64; 2], [[f64; 2]; 2], f64)> {
    let v = [b[0] - a[0], b[1] - a[1]];
    let length = v[0].hypot(v[1]);
    if length <= 1e-8 {
        return None;
    }
    let unit = v.map(|d| d / length);
    let at = (point[0] - a[0]) * unit[0] + (point[1] - a[1]) * unit[1];
    let (end, sign, distance) = if at < 0. {
        (a, -1., -at)
    } else if at > length {
        (b, 1., at - length)
    } else {
        return None;
    };
    if distance > limit {
        return None;
    }
    let xy = std::array::from_fn(|i| end[i] + sign * unit[i] * distance);
    let tail = std::array::from_fn(|i| end[i] + sign * unit[i] * limit);
    Some((xy, [end, tail], (xy[0] - point[0]).hypot(xy[1] - point[1])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guides_only_snap_beyond_the_finite_line() {
        let line = [[2., 3.], [12., 3.]];
        assert_eq!(
            extension([17., 4.], line, 8.),
            Some(([17., 3.], [[12., 3.], [20., 3.]], 1.))
        );
        assert_eq!(
            extension([-1., 5.], line, 8.),
            Some(([-1., 3.], [[2., 3.], [-6., 3.]], 2.))
        );
        assert!(extension([7., 3.], line, 8.).is_none());
        assert!(extension([24., 3.], line, 8.).is_none());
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
