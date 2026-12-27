use model::face::{SnapKind, Topology};

use super::*;

type XY = [f64; 2];
type Span = [XY; 2];
const DWELL: f64 = 0.25;
const HIT: f64 = 7.;

/// A full alignment line or an outward continuation starting at an edge endpoint.
#[derive(Clone, Copy)]
pub(super) struct Guide {
    origin: XY,
    direction: XY,
    ray: bool,
}

impl Guide {
    fn accepts(self, t: f64) -> bool {
        !self.ray || t >= 0.
    }

    fn at(self, t: f64) -> XY {
        [0, 1].map(|i| self.origin[i] + t * self.direction[i])
    }

    fn project(self, point: XY) -> Option<XY> {
        let d = sub(point, self.origin);
        let t = d[0] * self.direction[0] + d[1] * self.direction[1];
        self.accepts(t).then(|| self.at(t))
    }

    pub(super) fn screen_span(
        self,
        projection: Projection,
        plane: SketchPlane,
        size: [f32; 2],
    ) -> Option<[[f32; 2]; 2]> {
        // Sketch views are orthographic, so the projected direction is constant.
        let origin = plane.world(self.origin);
        let [u, v, _] = plane.axes();
        let direction = [0, 1, 2].map(|i| u[i] * self.direction[0] + v[i] * self.direction[1]);
        let (delta, _) = projection.screen_axis(origin, direction);
        clip(
            projection.screen(origin).map(f64::from),
            delta,
            size,
            self.ray,
        )
    }
}

fn clip(origin: XY, delta: XY, size: [f32; 2], ray: bool) -> Option<[[f32; 2]; 2]> {
    let mut from = if ray { 0. } else { f64::NEG_INFINITY };
    let mut to = f64::INFINITY;
    for i in 0..2 {
        let limit = f64::from(size[i]);
        if delta[i] == 0. {
            if !(0. ..=limit).contains(&origin[i]) {
                return None;
            }
        } else {
            let a = -origin[i] / delta[i];
            let b = (limit - origin[i]) / delta[i];
            from = from.max(a.min(b));
            to = to.min(a.max(b));
        }
    }
    (from < to && from.is_finite() && to.is_finite())
        .then(|| [from, to].map(|t| [0, 1].map(|i| (origin[i] + t * delta[i]) as f32)))
}

#[derive(Clone, Copy, PartialEq)]
enum Reference {
    Point(XY),
    Edge(Span),
}

#[derive(Default)]
pub(super) struct Guides {
    revision: Option<crate::tabs::RenderRevision>,
    moved: bool,
    pending: Option<(Reference, f64)>,
    picked: [Option<Reference>; 2],
}

impl Guides {
    pub(super) fn moved(&mut self) {
        self.moved = true;
    }

    pub(super) fn stop_hover(&mut self) {
        self.pending = None;
        self.moved = false;
    }

    pub(super) fn valid(&self, revision: crate::tabs::RenderRevision) -> bool {
        self.revision == Some(revision)
    }

    pub(super) fn points(&self) -> impl Iterator<Item = XY> + '_ {
        self.picked
            .iter()
            .flatten()
            .map(|reference| match *reference {
                Reference::Point(p) => p,
                Reference::Edge([a, b]) => [0, 1].map(|i| (a[i] + b[i]) / 2.),
            })
    }

    fn observe(&mut self, reference: Option<Reference>, now: f64) {
        let reference = reference.filter(|r| !self.picked.contains(&Some(*r)));
        if self.pending.map(|(r, _)| r) != reference {
            self.pending = reference.map(|r| (r, now + DWELL));
        }
    }

    fn acquire(&mut self, now: f64) -> bool {
        let Some((reference, _)) = self.pending.filter(|(_, due)| now >= *due) else {
            return false;
        };
        self.pending = None;
        self.picked = [Some(reference), self.picked[0]];
        true
    }

    pub(super) fn snap(
        &self,
        raw: XY,
        units: f64,
        accepts: impl Fn(XY) -> bool,
        edges: impl Iterator<Item = Span>,
    ) -> Option<Snap> {
        let guides = self.picked.map(|r| r.map_or([None; 2], Reference::guides));
        let through_points = two_point_guide(self.picked);
        let all = || guides.into_iter().flatten().flatten().chain(through_points);
        let tolerance = HIT * units;
        let in_range = |p| distance(p, raw) <= tolerance && accepts(p);
        let closest = |a: &(XY, _), b: &(XY, _)| distance(a.0, raw).total_cmp(&distance(b.0, raw));

        let crossings = guides[0].into_iter().flatten().flat_map(|a| {
            guides[1]
                .into_iter()
                .flatten()
                .filter_map(move |b| Some((intersection(a, b)?, [Some(a), Some(b)])))
        });
        // There can be no nearby mixed crossing unless at least one guide is nearby.
        let near: Vec<_> = all()
            .filter(|g| distance(g.project(raw).unwrap_or(g.origin), raw) <= tolerance)
            .collect();
        let mixed = (!near.is_empty())
            .then_some(edges)
            .into_iter()
            .flatten()
            .flat_map(|span| {
                near.iter()
                    .copied()
                    .filter_map(move |g| Some((segment_intersection(g, span)?, [Some(g), None])))
            });
        if let Some((point, guides)) = crossings
            .chain(mixed)
            .filter(|(p, _)| in_range(*p))
            .min_by(closest)
        {
            return Some(Snap {
                point,
                guides,
                crossing: true,
            });
        }
        all()
            .filter_map(|guide| {
                let p = guide.project(raw)?;
                in_range(p).then_some((p, [Some(guide), None]))
            })
            .min_by(closest)
            .map(|(point, guides)| Snap {
                point,
                guides,
                crossing: false,
            })
    }
}

pub(super) struct Snap {
    pub point: XY,
    pub guides: [Option<Guide>; 2],
    pub crossing: bool,
}

pub fn poll(tab: &mut Tab, now: f64, tx: &mut Tx) -> bool {
    let enabled = tab.model_ui.guides_on;
    let revision = tab.render_revision();
    let Some(s) = current(tab) else { return false };
    if !enabled || s.tool.is_none() {
        return false;
    }
    let invalidated = s.guides.revision.is_some_and(|r| r != revision);
    let moved = s.guides.moved && !invalidated;
    let candidate = moved.then(|| {
        let (screen, size) = s.pointer?;
        let projection = Projection::current(tab, size);
        let plane = plane(tab);
        let raw = projection.on_sketch(screen, plane)?;
        let tolerance = HIT * projection.world_per_pixel(plane.world(raw));
        let topology = sketch_faces::outline(tab, s.id.as_deref()?)?
            .topology
            .as_ref()?;
        reference_at(topology, raw, tolerance)
    });
    let guides = &mut current_mut(tab).unwrap().guides;
    if invalidated {
        *guides = Guides::default();
    }
    guides.revision = Some(revision);
    guides.moved = false;
    if let Some(candidate) = candidate {
        guides.observe(candidate, now);
    }
    if let Some((_, due)) = guides.pending
        && due > now
    {
        tx.wake_after(std::time::Duration::from_secs_f64(due - now));
    }
    let changed = guides.acquire(now) || invalidated;
    if changed {
        refresh_pointer(tab);
    }
    changed
}

fn reference_at(topology: &Topology, raw: XY, tolerance: f64) -> Option<Reference> {
    topology
        .snap_sites()
        .iter()
        .filter(|s| matches!(s.kind, SnapKind::Endpoint | SnapKind::Midpoint))
        .map(|s| (distance(s.point, raw), Reference::Point(s.point)))
        .filter(|(distance, _)| *distance <= tolerance)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .or_else(|| {
            topology
                .straight_edges()
                .filter_map(|(_, span)| {
                    let (p, t) = project(raw, span)?;
                    let near = distance(p, raw);
                    ((0. ..=1.).contains(&t) && near <= tolerance)
                        .then_some((near, Reference::Edge(span)))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
        })
        .map(|(_, r)| r)
}

impl Reference {
    fn guides(self) -> [Option<Guide>; 2] {
        let guide = |origin, direction, ray| {
            Some(Guide {
                origin,
                direction,
                ray,
            })
        };
        match self {
            Self::Point(p) => [guide(p, [1., 0.], false), guide(p, [0., 1.], false)],
            Self::Edge([a, b]) => {
                let len = distance(a, b);
                if len <= 1e-8 {
                    return [None; 2];
                }
                let direction = sub(b, a).map(|d| d / len);
                [
                    guide(a, direction.map(|d| -d), true),
                    guide(b, direction, true),
                ]
            }
        }
    }
}

fn two_point_guide(picked: [Option<Reference>; 2]) -> Option<Guide> {
    let [Some(Reference::Point(a)), Some(Reference::Point(b))] = picked else {
        return None;
    };
    let delta = sub(b, a);
    let len = delta[0].hypot(delta[1]);
    // Axis-aligned pairs already have this guide; coincident points have no direction.
    (len > 1e-8 && delta[0] != 0. && delta[1] != 0.).then(|| Guide {
        origin: a,
        direction: delta.map(|d| d / len),
        ray: false,
    })
}

fn sub(a: XY, b: XY) -> XY {
    [a[0] - b[0], a[1] - b[1]]
}

fn distance(a: XY, b: XY) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn project(p: XY, [a, b]: Span) -> Option<(XY, f64)> {
    let [x, y] = [b[0] - a[0], b[1] - a[1]];
    let len2 = x * x + y * y;
    if len2 <= 1e-16 {
        return None;
    }
    let t = ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / len2;
    Some(([a[0] + t * x, a[1] + t * y], t))
}

fn intersection(a: Guide, b: Guide) -> Option<XY> {
    let (t, _) = intersection_parameters(a, b)?;
    Some(a.at(t))
}

fn segment_intersection(guide: Guide, [a, b]: Span) -> Option<XY> {
    let len = distance(a, b);
    if len <= 1e-8 {
        return None;
    }
    let edge = Guide {
        origin: a,
        direction: sub(b, a).map(|d| d / len),
        ray: true,
    };
    let (t, s) = intersection_parameters(guide, edge)?;
    (s <= len).then(|| guide.at(t))
}

fn intersection_parameters(a: Guide, b: Guide) -> Option<(f64, f64)> {
    let cross = |a: XY, b: XY| a[0] * b[1] - a[1] * b[0];
    let (u, v, w) = (a.direction, b.direction, sub(b.origin, a.origin));
    let den = cross(u, v);
    if den.abs() <= 1e-9 {
        return None;
    }
    let (t, s) = (cross(w, v) / den, cross(w, u) / den);
    (a.accepts(t) && b.accepts(s)).then_some((t, s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acquisition_needs_a_continuous_dwell_and_keeps_two_distinct_references() {
        let [a, b, c] = [1., 2., 3.].map(|x| Reference::Point([x, 0.]));
        let mut guides = Guides::default();
        guides.observe(Some(a), 0.);
        guides.observe(None, 0.1);
        assert!(!guides.acquire(0.3));
        guides.observe(Some(a), 1.);
        guides.observe(Some(a), 1.2);
        assert!(guides.acquire(1.25));
        guides.observe(Some(a), 2.);
        assert!(!guides.acquire(2.3));
        for (reference, now) in [(b, 3.), (c, 4.)] {
            guides.observe(Some(reference), now);
            assert!(guides.acquire(now + DWELL));
        }
        assert!(guides.picked == [Some(c), Some(b)]);
        guides.observe(Some(a), 5.);
        guides.stop_hover();
        assert!(!guides.acquire(6.));
    }

    #[test]
    fn snap_uses_unbounded_continuations_and_crossings_before_single_guides() {
        let edge = Reference::Edge([[2., 3.], [12., 3.]]);
        let mut guides = Guides {
            picked: [Some(edge), None],
            ..Default::default()
        };
        let snap = |g: &Guides, raw| {
            g.snap(raw, 0.1, |_| true, std::iter::empty())
                .map(|p| p.point)
        };
        assert_eq!(snap(&guides, [17., 3.4]), Some([17., 3.]));
        assert_eq!(snap(&guides, [-3., 3.4]), Some([-3., 3.]));
        assert_eq!(snap(&guides, [8., 3.3]), None);
        assert_eq!(snap(&guides, [1000., 3.3]), Some([1000., 3.]));
        assert_eq!(snap(&guides, [-1000., 3.3]), Some([-1000., 3.]));
        guides.picked[1] = Some(Reference::Point([1000., 2000.]));
        assert_eq!(snap(&guides, [1000.3, 3.4]), Some([1000., 3.]));
        guides.picked[1] = Some(Reference::Point([17., 5.]));
        assert_eq!(snap(&guides, [17.3, 3.4]), Some([17., 3.]));
        let snap = guides
            .snap([17.3, 3.4], 0.1, |p| p[1] > 3., std::iter::empty())
            .unwrap();
        assert!(distance(snap.point, [17., 3.4]) < 1e-12);
        assert!(!snap.crossing);
        let horizontal = |p| Reference::Point(p).guides()[0].unwrap();
        assert_eq!(
            intersection(horizontal([0., 0.]), horizontal([2., 0.])),
            None
        );
        assert_eq!(
            intersection(horizontal([0., 0.]), horizontal([2., 1.])),
            None
        );
    }

    #[test]
    fn two_points_supply_an_unbounded_guide_at_their_angle() {
        let a = Some(Reference::Point([0., 0.]));
        let b = Some(Reference::Point([4., 3.]));
        for picked in [[a, b], [b, a]] {
            let guides = Guides {
                picked,
                ..Default::default()
            };
            for [x, y] in [[2., 1.5], [400., 300.], [-400., -300.]] {
                let snap = guides
                    .snap([x, y + 0.4], 0.1, |_| true, std::iter::empty())
                    .unwrap();
                assert!(distance(snap.point, [x + 0.192, y + 0.144]) < 1e-10);
                assert!(!snap.crossing);
            }
        }
        assert!(two_point_guide([a, a]).is_none());
        assert!(two_point_guide([a, Some(Reference::Point([4., 0.]))]).is_none());
        assert!(two_point_guide([a, Some(Reference::Edge([[0., 0.], [4., 3.]]))]).is_none());
    }

    #[test]
    fn angled_guide_crosses_the_actual_sketch_segment_only() {
        let guides = Guides {
            picked: [
                Some(Reference::Point([0., 0.])),
                Some(Reference::Point([4., 3.])),
            ],
            ..Default::default()
        };
        let raw = [8.2, 6.1];
        let snap = |edge| guides.snap(raw, 0.1, |_| true, [edge].into_iter()).unwrap();
        let crossing = snap([[8., 4.], [8., 9.]]);
        assert!(crossing.crossing);
        assert!(distance(crossing.point, [8., 6.]) < 1e-12);
        assert!(!snap([[8., 7.], [8., 9.]]).crossing);
    }

    #[test]
    fn guide_strokes_clip_to_the_viewport_and_preserve_the_ray_start() {
        let size = [100., 80.];
        assert_eq!(
            clip([120., 40.], [1., 0.], size, false),
            Some([[0., 40.], [100., 40.]])
        );
        assert_eq!(
            clip([120., 40.], [-1., 0.], size, true),
            Some([[100., 40.], [0., 40.]])
        );
        assert_eq!(clip([120., 40.], [1., 0.], size, true), None);
        assert_eq!(
            clip([30., 40.], [1., 1.], size, true),
            Some([[30., 40.], [70., 80.]])
        );
        assert_eq!(clip([120., 40.], [0., 1.], size, false), None);
    }
}
