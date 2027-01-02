//! Sketch boundary references use source curves and their junctions, never mesh indices.
use super::*;

pub type Point = [f64; 2];
pub type Boundary = Vec<Vec<[String; 3]>>;

mod line_edit;
pub use line_edit::{LineEdit, LineEditMode, LineEditScalars, delete_lines, delete_lines_with};
const EPS: f64 = 1e-7;

pub(super) fn read_selection(arg: Tokens<'_>) -> Result<Option<(Range<usize>, Boundary)>, String> {
    if arg.len() == 1 {
        return Ok(None);
    }
    if arg.word(1) != "." || arg.word(2) != "face" {
        return Err("Expected sketch.face({ paths: [...] })".into());
    }
    let args = arg.slice(3..arg.len()).list("(", ")")?;
    let [options] = args.as_slice() else {
        return Err("Expected one face selection".into());
    };
    let options = options.options()?;
    if options.len() != 1 {
        return Err("A sketch face needs paths".into());
    }
    let paths = options.get("paths").ok_or("A sketch face needs paths")?;
    // JSON arrays are also legal in this subset, but use the token reader to allow comments and trailing commas.
    let mut boundary = Vec::new();
    for path in paths.list("[", "]")? {
        let mut spans = Vec::new();
        for span in path.list("[", "]")? {
            let parts = span.list("[", "]")?;
            let [edge, from, to] = parts.as_slice() else {
                return Err("A boundary span needs an edge and two junctions".into());
            };
            let string = |v: Tokens<'_>| {
                serde_json::from_str::<String>(v.text())
                    .map_err(|_| "A boundary reference must be a string")
            };
            spans.push([string(*edge)?, string(*from)?, string(*to)?]);
        }
        if spans.is_empty() {
            return Err("A boundary path must not be empty".into());
        }
        boundary.push(spans);
    }
    if boundary.is_empty() {
        return Err("Select at least one enclosed face".into());
    }
    Ok(Some((arg.span(), boundary)))
}

pub fn selection_source(sketch: &str, paths: &Boundary) -> String {
    format!(
        "{sketch}.face({{ paths: {} }})",
        serde_json::to_string(paths).expect("string arrays")
    )
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: Point, t: f64) -> Point {
    [a[0] * t, a[1] * t]
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn norm(a: Point) -> f64 {
    a[0].hypot(a[1])
}
fn near(a: Point, b: Point) -> bool {
    norm(sub(a, b)) <= EPS
}
fn left(a: Point) -> Point {
    [-a[1], a[0]]
}
fn unit(a: f64) -> Point {
    [a.cos(), a.sin()]
}

#[derive(Clone, Debug, PartialEq)]
enum Curve {
    Line(Point, Point),
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

impl Curve {
    fn at(&self, t: f64) -> Point {
        match *self {
            Self::Line(a, b) => add(a, mul(sub(b, a), t)),
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => add(center, mul(unit(start + sweep * t), radius)),
        }
    }
    fn tangent(&self, t: f64) -> Point {
        match *self {
            Self::Line(a, b) => sub(b, a),
            Self::Arc { start, sweep, .. } => mul(left(unit(start + sweep * t)), sweep.signum()),
        }
    }
    fn param(&self, p: Point) -> Option<f64> {
        if near(self.at(0.), p) {
            return Some(0.);
        }
        if near(self.at(1.), p) {
            return Some(1.);
        }
        let t = match *self {
            Self::Line(a, b) => {
                let d = sub(b, a);
                dot(d, sub(p, a)) / dot(d, d)
            }
            Self::Arc {
                center,
                start,
                sweep,
                ..
            } => {
                let [x, y] = sub(p, center);
                ((y.atan2(x) - start) * sweep.signum()).rem_euclid(std::f64::consts::TAU)
                    / sweep.abs()
            }
        };
        (t > 0. && t < 1. && near(self.at(t), p)).then_some(t)
    }
    fn span(&self, from: f64, to: f64) -> Self {
        match *self {
            Self::Line(..) => Self::Line(self.at(from), self.at(to)),
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => Self::Arc {
                center,
                radius,
                start: start + sweep * from,
                sweep: sweep * (to - from),
            },
        }
    }

    fn sample(&self, from: f64, to: f64) -> impl Iterator<Item = Point> + '_ {
        let n = match self {
            Self::Line(..) => 1,
            Self::Arc { sweep, .. } => ((sweep * (to - from)).abs() * 16. / std::f64::consts::PI)
                .ceil()
                .max(1.) as usize,
        };
        (0..n).map(move |i| self.at(from + (to - from) * i as f64 / n as f64))
    }
}

fn line_circle_hits(p: Point, q: Point, center: Point, radius: f64) -> Option<[Point; 2]> {
    let d = sub(q, p);
    let e = mul(d, 1. / norm(d));
    let foot = add(p, mul(e, dot(sub(center, p), e)));
    let h2 = radius * radius - dot(sub(foot, center), sub(foot, center));
    if h2 < -EPS {
        return None;
    }
    let h = mul(e, h2.max(0.).sqrt());
    Some([add(foot, h), sub(foot, h)])
}

fn intersections(a: &Curve, b: &Curve) -> Result<Vec<Point>, String> {
    let mut pts: Vec<Point> = match (a, b) {
        (Curve::Line(p, q), Curve::Line(u, v)) => {
            let d = sub(*q, *p);
            let e = sub(*v, *u);
            let det = cross(d, e);
            if det.abs() <= EPS * norm(d) * norm(e) {
                // Shared endpoints are valid, but overlapping intervals are ambiguous.
                let mut common = [*p, *q, *u, *v]
                    .into_iter()
                    .filter(|&p| a.param(p).is_some() && b.param(p).is_some())
                    .collect::<Vec<_>>();
                common.dedup_by(|a, b| near(*a, *b));
                if common
                    .first()
                    .is_some_and(|&p| common.iter().any(|&q| !near(p, q)))
                {
                    return Err("Overlapping sketch edges cannot define a unique face".into());
                }
                common
            } else {
                vec![add(*p, mul(d, cross(sub(*u, *p), e) / det))]
            }
        }
        (Curve::Line(p, q), Curve::Arc { center, radius, .. })
        | (Curve::Arc { center, radius, .. }, Curve::Line(p, q)) => {
            line_circle_hits(*p, *q, *center, *radius).map_or_else(Vec::new, Vec::from)
        }
        (
            Curve::Arc {
                center: p,
                radius: r,
                ..
            },
            Curve::Arc {
                center: q,
                radius: s,
                ..
            },
        ) => {
            let d = sub(*q, *p);
            let length = norm(d);
            if length <= EPS {
                if (r - s).abs() <= EPS {
                    if [a.at(0.5), b.at(0.5)].into_iter().any(|p| {
                        a.param(p).is_some_and(|t| t > 0. && t < 1.)
                            && b.param(p).is_some_and(|t| t > 0. && t < 1.)
                    }) {
                        return Err("Overlapping sketch arcs cannot define a unique face".into());
                    }
                    vec![a.at(0.), a.at(1.), b.at(0.), b.at(1.)]
                } else {
                    vec![]
                }
            } else {
                let x = (r * r - s * s + length * length) / (2. * length);
                let h2 = r * r - x * x;
                if h2 < -EPS {
                    vec![]
                } else {
                    let e = mul(d, 1. / length);
                    let m = add(*p, mul(e, x));
                    let n = mul(left(e), h2.max(0.).sqrt());
                    vec![add(m, n), sub(m, n)]
                }
            }
        }
    };
    pts.retain(|&p| a.param(p).is_some() && b.param(p).is_some());
    pts.sort_by(|&p, &q| a.param(p).unwrap().total_cmp(&a.param(q).unwrap()));
    pts.dedup_by(|a, b| near(*a, *b));
    Ok(pts)
}

#[derive(Debug, PartialEq)]
struct Edge {
    key: String,
    curve: Curve,
    construction: bool,
}

/// The order breaks ties between coincident sites.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SnapKind {
    Endpoint,
    Intersection,
    FixedIntersection,
    Midpoint,
    Center,
}

impl SnapKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Endpoint => "Endpoint",
            Self::Intersection => "Intersection",
            Self::FixedIntersection => "Intersection (fixed)",
            Self::Midpoint => "Midpoint",
            Self::Center => "Center",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct SnapSite {
    pub point: Point,
    pub kind: SnapKind,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    curve: usize,
    ends: [usize; 2],
    ts: [f64; 2],
}

#[derive(Debug, PartialEq)]
pub struct Topology {
    edges: Vec<Edge>,
    vertices: Vec<Point>,
    anchors: BTreeMap<String, usize>,
    pieces: Vec<Piece>,
    faces: Vec<Vec<Vec<usize>>>,
    snaps: Vec<SnapSite>,
}

pub(crate) struct SketchGeometry {
    pub outlines: Vec<(bool, Vec<Point>)>,
    pub topology: Result<Topology, String>,
    pub constraints: Option<super::sketch_constraints::Report>,
}

pub(crate) fn geometry(
    sketch: &Sketch,
    source: &str,
    mut evaluate: impl FnMut(&[&str]) -> Result<Vec<f64>, String>,
) -> Result<SketchGeometry, String> {
    let solved = super::sketch_constraints::solve(sketch, source, &mut evaluate)?;
    let mut edges = Vec::<Edge>::new();
    let mut centers = BTreeMap::<String, Point>::new();
    let mut outlines = Vec::new();
    for (key, drawing) in sketch.keys.iter().zip(&sketch.drawings) {
        let vals = |ranges: &[Range<usize>]| {
            ranges
                .iter()
                .map(|r| source[r.clone()].trim())
                .collect::<Vec<_>>()
        };
        let (closed, construction, transform, center, curves): (_, _, _, _, Vec<(&str, Curve)>) =
            match drawing {
                Drawing::Line {
                    ends, construction, ..
                } => {
                    let mut point = |end: &LineEnd| -> Result<Point, String> {
                        match end {
                            LineEnd::Point(fields) => evaluate(&vals(fields))?
                                .try_into()
                                .map_err(|_| "Invalid line endpoint".into()),
                            LineEnd::OnEdge { edge, at } => {
                                let [t]: [f64; 1] = evaluate(&vals(std::slice::from_ref(at)))?
                                    .try_into()
                                    .map_err(|_| "Invalid linked endpoint")?;
                                if !(0. ..=1.).contains(&t) {
                                    return Err("Linked endpoint t must be between 0 and 1".into());
                                }
                                Ok(edges
                                    .iter()
                                    .find(|e| e.key == *edge)
                                    .ok_or("Linked line endpoint needs an earlier drawing edge")?
                                    .curve
                                    .at(t))
                            }
                            LineEnd::Center(name) => centers.get(name).copied().ok_or_else(|| {
                                format!("Linked center {name} needs an earlier drawing or arc")
                            }),
                            LineEnd::Intersection([a, b]) => {
                                let error = || {
                                    format!(
                                        "Linked intersection of {a} and {b} no longer has one crossing"
                                    )
                                };
                                let curve = |name| {
                                    edges
                                        .iter()
                                        .find(|edge| &edge.key == name)
                                        .map(|edge| &edge.curve)
                                        .ok_or_else(error)
                                };
                                let points =
                                    intersections(curve(a)?, curve(b)?).map_err(|_| error())?;
                                match points.as_slice() {
                                    [p] => Ok(*p),
                                    _ => Err(error()),
                                }
                            }
                        }
                    };
                    let (a, b) = if let (Some(a), Some(b)) = (
                        solved.points.get(&format!("{key}.from")),
                        solved.points.get(&format!("{key}.to")),
                    ) {
                        (*a, *b)
                    } else {
                        (point(&ends[0])?, point(&ends[1])?)
                    };
                    if near(a, b) {
                        return Err("Sketch line endpoints must be distinct".into());
                    }
                    (
                        false,
                        *construction,
                        ([0., 0.], [1., 1.], 0.),
                        None,
                        vec![("line", Curve::Line(a, b))],
                    )
                }
                Drawing::Circle { fields } => {
                    let [x, y, r] = evaluate(&vals(fields))?
                        .try_into()
                        .map_err(|_| "Invalid circle")?;
                    let center = solved
                        .points
                        .get(&format!("{key}.center"))
                        .copied()
                        .unwrap_or([x, y]);
                    let radius = solved.radii.get(key).copied().unwrap_or(r);
                    if radius <= EPS {
                        return Err("Sketch circle needs a positive radius".into());
                    }
                    let pi = std::f64::consts::PI;
                    (
                        true,
                        false,
                        ([0., 0.], [1., 1.], 0.),
                        Some(center),
                        vec![
                            (
                                "upper",
                                Curve::Arc {
                                    center,
                                    radius,
                                    start: 0.,
                                    sweep: pi,
                                },
                            ),
                            (
                                "lower",
                                Curve::Arc {
                                    center,
                                    radius,
                                    start: pi,
                                    sweep: pi,
                                },
                            ),
                        ],
                    )
                }
                Drawing::Arc { fields, clockwise } => {
                    let [x, y, ax, ay, bx, by] = evaluate(&vals(fields))?
                        .try_into()
                        .map_err(|_| "Invalid arc")?;
                    let get = |role, fallback| {
                        solved
                            .points
                            .get(&format!("{key}.{role}"))
                            .copied()
                            .unwrap_or(fallback)
                    };
                    let center = get("center", [x, y]);
                    let a = get("from", [ax, ay]);
                    let b = get("to", [bx, by]);
                    let u = sub(a, center);
                    let v = sub(b, center);
                    let radius = norm(u);
                    if radius <= EPS
                        || (radius - norm(v)).abs() > EPS.max(radius * 1e-8)
                        || near(a, b)
                    {
                        return Err(
                            "Sketch arc needs distinct endpoints at the same positive radius"
                                .into(),
                        );
                    }
                    let start = u[1].atan2(u[0]);
                    let end = v[1].atan2(v[0]);
                    let tau = std::f64::consts::TAU;
                    let sweep = if *clockwise {
                        -(start - end).rem_euclid(tau)
                    } else {
                        (end - start).rem_euclid(tau)
                    };
                    (
                        false,
                        false,
                        ([0., 0.], [1., 1.], 0.),
                        Some(center),
                        vec![(
                            "arc",
                            Curve::Arc {
                                center,
                                radius,
                                start,
                                sweep,
                            },
                        )],
                    )
                }
                Drawing::Rectangle {
                    fields,
                    radius,
                    direction,
                } => {
                    let mut input = vals(fields);
                    input.push(radius.as_ref().map_or("0", |r| source[r.clone()].trim()));
                    let [x, y, w, h, r] = evaluate(&input)?
                        .try_into()
                        .map_err(|_| "Invalid rectangle")?;
                    if w <= 0. || h <= 0. || r < 0. || 2. * r > w.min(h) {
                        return Err("Invalid rectangle size or cornerRadius".into());
                    }
                    let q = std::f64::consts::FRAC_PI_2;
                    let mut curves = vec![];
                    let corners = [[w - r, r], [w - r, h - r], [r, h - r], [r, r]];
                    for i in 0..4 {
                        let arc = Curve::Arc {
                            center: corners[i],
                            radius: r,
                            start: (i as f64 - 1.) * q,
                            sweep: q,
                        };
                        let next = Curve::Arc {
                            center: corners[(i + 1) % 4],
                            radius: r,
                            start: i as f64 * q,
                            sweep: q,
                        };
                        if r > EPS {
                            curves.push((["br", "tr", "tl", "bl"][i], arc.clone()));
                        }
                        if !near(arc.at(1.), next.at(0.)) {
                            curves.push((
                                ["right", "top", "left", "bottom"][i],
                                Curve::Line(arc.at(1.), next.at(0.)),
                            ));
                        }
                    }
                    (
                        true,
                        false,
                        ([x, y], direction.map(f64::from), 0.),
                        Some([w / 2., h / 2.]),
                        curves,
                    )
                }
                Drawing::Slot { fields } => {
                    let [x, y, w, len, angle] = evaluate(&vals(fields))?
                        .try_into()
                        .map_err(|_| "Invalid slot")?;
                    if w <= 0. || len < w {
                        return Err("Slot length must be at least its positive width".into());
                    }
                    let a = (len - w) / 2.;
                    let r = w / 2.;
                    let q = std::f64::consts::FRAC_PI_2;
                    let mut curves = vec![(
                        "end",
                        Curve::Arc {
                            center: [a, 0.],
                            radius: r,
                            start: -q,
                            sweep: 2. * q,
                        },
                    )];
                    if a > EPS {
                        curves.push(("upper", Curve::Line([a, r], [-a, r])));
                    }
                    curves.push((
                        "start",
                        Curve::Arc {
                            center: [-a, 0.],
                            radius: r,
                            start: q,
                            sweep: 2. * q,
                        },
                    ));
                    if a > EPS {
                        curves.push(("lower", Curve::Line([-a, -r], [a, -r])));
                    }
                    (
                        true,
                        false,
                        ([x, y], [1., 1.], angle.to_radians()),
                        Some([0.; 2]),
                        curves,
                    )
                }
            };
        let (offset, [sx, sy], angle) = transform;
        let [cos, sin] = unit(angle);
        let xy = |[x, y]: Point| {
            add(
                offset,
                [cos * sx * x - sin * sy * y, sin * sx * x + cos * sy * y],
            )
        };
        if let Some(center) = center {
            centers.insert(key.clone(), xy(center));
        }
        let curves: Vec<_> = curves
            .into_iter()
            .map(|(name, curve)| {
                let curve = match curve {
                    Curve::Line(a, b) => Curve::Line(xy(a), xy(b)),
                    Curve::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    } => {
                        let delta = sub(xy(add(center, unit(start))), xy(center));
                        Curve::Arc {
                            center: xy(center),
                            radius,
                            start: delta[1].atan2(delta[0]),
                            sweep: sweep * sx * sy,
                        }
                    }
                };
                let key = format!("{key}.{name}");
                if let Curve::Arc { center, .. } = curve {
                    centers.insert(key.clone(), center);
                }
                Edge {
                    key,
                    curve,
                    construction,
                }
            })
            .collect();
        let mut points: Vec<_> = curves
            .iter()
            .flat_map(|edge| edge.curve.sample(0., 1.))
            .collect();
        if !closed {
            points.push(curves.last().unwrap().curve.at(1.));
        }
        outlines.push((closed, points));
        edges.extend(curves);
    }
    for relation in sketch
        .constraints
        .iter()
        .filter(|r| r.kind == super::sketch_constraints::Kind::Tangent)
    {
        let find = |name| edges.iter().find(|e| e.key == name).map(|e| &e.curve);
        let [a, b] = [&relation.refs[0], &relation.refs[1]];
        let (line, arc) = if let Some(line) = find(format!("{a}.line")) {
            (Some(line), find(format!("{b}.arc")))
        } else {
            (find(format!("{b}.line")), find(format!("{a}.arc")))
        };
        let contact = if let (Some(Curve::Line(p, q)), Some(curve @ Curve::Arc { center, .. })) =
            (line, arc)
        {
            let d = sub(*q, *p);
            let t = dot(sub(*center, *p), d) / dot(d, d);
            (-EPS..=1. + EPS).contains(&t) && curve.param(add(*p, mul(d, t))).is_some()
        } else {
            false
        };
        if !contact {
            return Err(format!(
                "Constraint {}: tangent contact is outside the line or arc",
                relation.id
            ));
        }
    }
    edges.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(SketchGeometry {
        outlines,
        topology: Topology::build(edges, centers),
        constraints: solved.report,
    })
}

impl Topology {
    fn build(edges: Vec<Edge>, centers: BTreeMap<String, Point>) -> Result<Self, String> {
        if edges.len() > 1024 {
            return Err("Sketch face detection is limited to 1024 edges".into());
        }
        let mut topology = Self {
            edges,
            vertices: vec![],
            anchors: BTreeMap::new(),
            pieces: vec![],
            faces: vec![],
            snaps: vec![],
        };
        let mut snaps: Vec<_> = centers
            .into_iter()
            .map(|(name, point)| SnapSite {
                point,
                kind: SnapKind::Center,
                source: format!("{{ center: {name:?} }}"),
            })
            .collect();
        let mut splits = vec![Vec::<(f64, usize)>::new(); topology.edges.len()];
        for (i, ts) in splits.iter_mut().enumerate() {
            for t in [0., 0.5, 1.] {
                let edge = &topology.edges[i];
                let point = edge.curve.at(t);
                snaps.push(SnapSite {
                    point,
                    kind: if t == 0.5 {
                        SnapKind::Midpoint
                    } else {
                        SnapKind::Endpoint
                    },
                    source: format!("{{ edge: {:?}, t: {t} }}", edge.key),
                });
                if t != 0.5 && !edge.construction {
                    let key = format!("{}@{t}", edge.key);
                    ts.push((t, topology.vertex(key, point)));
                }
            }
        }
        for i in 0..topology.edges.len() {
            for j in i + 1..topology.edges.len() {
                let a = &topology.edges[i];
                let b = &topology.edges[j];
                let partitions = !a.construction && !b.construction;
                let points = match intersections(&a.curve, &b.curve) {
                    Err(_) if !partitions => continue,
                    result => result?,
                };
                let len = points.len();
                for point in &points {
                    if [&a.curve, &b.curve]
                        .iter()
                        .any(|curve| [0., 1.].iter().any(|&t| near(*point, curve.at(t))))
                    {
                        continue;
                    }
                    if snaps.len() >= 16384 {
                        return Err("Sketch has too many snap sites".into());
                    }
                    let (kind, source) = if len == 1 {
                        (
                            SnapKind::Intersection,
                            format!("{{ intersection: [{:?}, {:?}] }}", a.key, b.key),
                        )
                    } else {
                        (
                            SnapKind::FixedIntersection,
                            format!("[{},{}]", point[0], point[1]),
                        )
                    };
                    snaps.push(SnapSite {
                        point: *point,
                        kind,
                        source,
                    });
                }
                if !partitions {
                    continue;
                }
                let junctions = points
                    .into_iter()
                    .enumerate()
                    .map(|(n, p)| {
                        (
                            format!("{}&{}:{n}/{len}", a.key, b.key),
                            p,
                            a.curve.param(p).unwrap(),
                            b.curve.param(p).unwrap(),
                        )
                    })
                    .collect::<Vec<_>>();
                for (key, p, t, u) in junctions {
                    let vertex = topology.vertex(key, p);
                    splits[i].push((t, vertex));
                    splits[j].push((u, vertex));
                }
                if topology.vertices.len() > 8192 {
                    return Err("Sketch has too many face junctions".into());
                }
            }
        }
        // Sort by position first to keep coalescing local even in dense sketches.
        snaps.sort_by(|a, b| {
            a.point[0]
                .total_cmp(&b.point[0])
                .then_with(|| a.kind.cmp(&b.kind))
                .then_with(|| a.source.cmp(&b.source))
        });
        for site in snaps {
            if let Some(prior) = topology
                .snaps
                .iter_mut()
                .rev()
                .take_while(|prior| site.point[0] - prior.point[0] <= EPS)
                .find(|prior| near(prior.point, site.point))
            {
                if site.kind < prior.kind {
                    *prior = site;
                }
            } else {
                topology.snaps.push(site);
            }
        }
        for (curve, mut ts) in splits.into_iter().enumerate() {
            ts.sort_by(|a, b| a.0.total_cmp(&b.0));
            ts.dedup_by_key(|(_, v)| *v);
            for w in ts.windows(2) {
                topology.pieces.push(Piece {
                    curve,
                    ends: [w[0].1, w[1].1],
                    ts: [w[0].0, w[1].0],
                });
            }
        }
        let all: BTreeSet<_> = (0..topology.pieces.len() * 2).collect();
        let walks = topology.walks(&all)?;
        let mut owner = vec![0; all.len()];
        for (i, walk) in walks.iter().enumerate() {
            for &e in walk {
                owner[e] = i;
            }
        }
        // An edge with the same face on both sides is a dangling or bridging line.
        let active = all
            .into_iter()
            .filter(|&e| owner[e] != owner[e ^ 1])
            .collect();
        let mut positive = Vec::new();
        let mut negative = Vec::new();
        for path in topology.walks(&active)? {
            let polygon = topology.path_points(&path);
            let area = area(&polygon);
            if area > EPS {
                positive.push((area, polygon, vec![path]));
            } else if area < -EPS {
                negative.push(path);
            }
        }
        for path in negative {
            let (curve, a, b) = topology.range(path[0]);
            let p = curve.at((a + b) * 0.5);
            let d = mul(left(curve.tangent((a + b) * 0.5)), (b - a).signum());
            let witness = add(p, mul(d, EPS * 32. / norm(d)));
            if let Some((_, _, paths)) = positive
                .iter_mut()
                .filter(|(_, poly, _)| contains(poly, witness))
                .min_by(|a, b| a.0.total_cmp(&b.0))
            {
                paths.push(path);
            }
        }
        topology.faces = positive.into_iter().map(|(_, _, paths)| paths).collect();
        Ok(topology)
    }

    fn vertex(&mut self, key: String, p: Point) -> usize {
        let v = self
            .vertices
            .iter()
            .position(|&q| near(p, q))
            .unwrap_or_else(|| {
                self.vertices.push(p);
                self.vertices.len() - 1
            });
        self.anchors.insert(key, v);
        v
    }

    fn ends(&self, e: usize) -> [usize; 2] {
        let [a, b] = self.pieces[e / 2].ends;
        if e.is_multiple_of(2) { [a, b] } else { [b, a] }
    }

    fn range(&self, e: usize) -> (&Curve, f64, f64) {
        let piece = self.pieces[e / 2];
        let [a, b] = piece.ts;
        let curve = &self.edges[piece.curve].curve;
        if e.is_multiple_of(2) {
            (curve, a, b)
        } else {
            (curve, b, a)
        }
    }

    fn walks(&self, active: &BTreeSet<usize>) -> Result<Vec<Vec<usize>>, String> {
        let mut outgoing = vec![Vec::new(); self.vertices.len()];
        for e in 0..self.pieces.len() * 2 {
            outgoing[self.ends(e)[0]].push(e);
        }
        for rays in &mut outgoing {
            let angle = |e| {
                let (curve, a, b) = self.range(e);
                let [x, y] = sub(curve.at(a + (b - a) * 0.001), curve.at(a));
                y.atan2(x)
            };
            rays.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)).then(a.cmp(&b)));
        }
        let mut unseen = active.clone();
        let mut walks = vec![];
        while let Some(&start) = unseen.first() {
            let mut path = vec![];
            let mut edge = start;
            loop {
                if !unseen.remove(&edge) {
                    return Err("Ambiguous sketch face boundary".into());
                }
                path.push(edge);
                let rays = &outgoing[self.ends(edge)[1]];
                let rev = rays.iter().position(|&e| e == edge ^ 1).unwrap();
                edge = (1..=rays.len())
                    .map(|i| rays[(rev + rays.len() - i) % rays.len()])
                    .find(|e| active.contains(e))
                    .ok_or("Open sketch face boundary")?;
                if edge == start {
                    break;
                }
            }
            walks.push(path);
        }
        Ok(walks)
    }

    fn path_points(&self, path: &[usize]) -> Vec<Point> {
        path.iter()
            .flat_map(|&e| {
                let (curve, a, b) = self.range(e);
                curve.sample(a, b)
            })
            .collect()
    }

    pub fn constraint_paths(&self, reference: &str) -> Vec<Vec<Point>> {
        let edge = |key| self.edges.iter().find(|e| e.key == key).map(|e| &e.curve);
        if let Some((key, role)) = reference.rsplit_once('.') {
            let curve = edge(format!("{key}.line"))
                .or_else(|| edge(format!("{key}.arc")))
                .or_else(|| edge(format!("{key}.upper")));
            let position = match (role, curve) {
                ("from", Some(c)) => Some(c.at(0.)),
                ("to", Some(c)) => Some(c.at(1.)),
                ("center", Some(Curve::Arc { center, .. })) => Some(*center),
                _ => None,
            };
            return position.map(|p| vec![vec![p]]).unwrap_or_default();
        }
        ["line", "arc", "upper", "lower"]
            .into_iter()
            .filter_map(|suffix| {
                let curve = edge(format!("{reference}.{suffix}"))?;
                Some(
                    curve
                        .sample(0., 1.)
                        .chain(std::iter::once(curve.at(1.)))
                        .collect(),
                )
            })
            .collect()
    }

    pub fn snap_sites(&self) -> &[SnapSite] {
        &self.snaps
    }

    pub fn straight_edges(&self) -> impl Iterator<Item = (&str, [Point; 2])> + '_ {
        self.edges.iter().filter_map(|edge| match edge.curve {
            Curve::Line(a, b) => Some((edge.key.as_str(), [a, b])),
            Curve::Arc { .. } => None,
        })
    }

    pub fn snap(&self, point: Point, tolerance: f64) -> Option<(&str, f64, Point)> {
        self.edges
            .iter()
            .filter_map(|edge| {
                let c = &edge.curve;
                let candidate = match *c {
                    Curve::Line(a, b) => {
                        let d = sub(b, a);
                        Some((dot(d, sub(point, a)) / dot(d, d)).clamp(0., 1.))
                    }
                    Curve::Arc { center, radius, .. } => {
                        let d = sub(point, center);
                        let n = norm(d);
                        (n > EPS)
                            .then(|| add(center, mul(d, radius / n)))
                            .and_then(|p| c.param(p))
                    }
                };
                [Some(0.), Some(1.), candidate]
                    .into_iter()
                    .flatten()
                    .map(|t| (t, c.at(t)))
                    .min_by(|a, b| norm(sub(a.1, point)).total_cmp(&norm(sub(b.1, point))))
                    .map(|(t, p)| (edge.key.as_str(), t, p))
            })
            .filter(|e| norm(sub(e.2, point)) <= tolerance)
            .min_by(|a, b| norm(sub(a.2, point)).total_cmp(&norm(sub(b.2, point))))
    }

    pub fn face_at(&self, point: Point) -> Option<usize> {
        self.faces.iter().position(|paths| {
            paths
                .iter()
                .filter(|path| contains(&self.path_points(path), point))
                .count()
                % 2
                == 1
        })
    }

    pub fn face_paths(&self, face: usize) -> Option<Vec<Vec<Point>>> {
        Some(
            self.faces
                .get(face)?
                .iter()
                .map(|path| self.path_points(path))
                .collect(),
        )
    }

    pub fn faces(&self) -> Vec<Vec<Vec<Point>>> {
        self.faces
            .iter()
            .map(|paths| paths.iter().map(|path| self.path_points(path)).collect())
            .collect()
    }

    pub fn boundary(&self, selected: &BTreeSet<usize>) -> Result<Boundary, String> {
        let mut outline = BTreeSet::new();
        for &face in selected {
            for &edge in self
                .faces
                .get(face)
                .ok_or("Sketch selection is no longer current")?
                .iter()
                .flatten()
            {
                if !outline.remove(&(edge ^ 1)) {
                    outline.insert(edge);
                }
            }
        }
        if outline.is_empty() {
            return Err("Select at least one sketch face".into());
        }
        let mut loops = vec![];
        for path in self.walks(&outline)? {
            let mut spans: Vec<(usize, usize, usize, bool)> = Vec::new();
            for e in path {
                let key = self.pieces[e / 2].curve;
                let [from, to] = self.ends(e);
                if let Some((curve, _, end, forward)) = spans.last_mut()
                    && *curve == key
                    && *end == from
                    && *forward == e.is_multiple_of(2)
                {
                    *end = to;
                } else {
                    spans.push((key, from, to, e.is_multiple_of(2)));
                }
            }
            if spans.len() > 1
                && spans.first().unwrap().0 == spans.last().unwrap().0
                && spans.first().unwrap().3 == spans.last().unwrap().3
            {
                spans[0].1 = spans.pop().unwrap().1;
            }
            let mut refs = Vec::with_capacity(spans.len());
            for (i, &(edge, from, to, _)) in spans.iter().enumerate() {
                let key = &self.edges[edge].key;
                let prev = &self.edges[spans[(i + spans.len() - 1) % spans.len()].0].key;
                let next = &self.edges[spans[(i + 1) % spans.len()].0].key;
                refs.push([
                    key.clone(),
                    self.boundary_anchor(from, prev, key)?,
                    self.boundary_anchor(to, key, next)?,
                ]);
            }
            let start = refs.iter().enumerate().min_by_key(|(_, r)| *r).unwrap().0;
            refs.rotate_left(start);
            loops.push(refs);
        }
        loops.sort();
        Ok(loops)
    }

    fn boundary_anchor(&self, vertex: usize, a: &str, b: &str) -> Result<String, String> {
        // Only the two curves bounding this corner may name it. An unrelated
        // line snapped here must not become a dependency of the selected face.
        let [a, b] = [a.min(b), a.max(b)];
        for edge in [a, b] {
            for end in [0, 1] {
                let key = format!("{edge}@{end}");
                if self.anchors.get(&key) == Some(&vertex) {
                    return Ok(key);
                }
            }
        }
        let prefix = format!("{a}&{b}:");
        self.anchors
            .range(prefix.clone()..)
            .take_while(|(key, _)| key.starts_with(&prefix))
            .find_map(|(key, &v)| (v == vertex).then(|| key.clone()))
            .ok_or_else(|| "No stable junction for this sketch boundary".into())
    }

    fn resolve_anchor(&self, key: &str, a: &Edge, b: &Edge) -> Option<Point> {
        let edge_name = |name: &str| {
            name.rsplit_once('.')
                .is_some_and(|(key, edge)| is_identifier(key) && is_identifier(edge))
        };
        let belongs = if let Some((edge, "0" | "1")) = key.rsplit_once('@') {
            if !edge_name(edge) {
                return None;
            }
            edge == a.key || edge == b.key
        } else {
            let (pair, ordinal) = key.split_once(':')?;
            let (left, right) = pair.split_once('&')?;
            let (index, count) = ordinal.split_once('/')?;
            if !edge_name(left)
                || !edge_name(right)
                || index.parse::<usize>().ok()? >= count.parse::<usize>().ok()?
            {
                return None;
            }
            (left == a.key && right == b.key) || (left == b.key && right == a.key)
        };
        if belongs {
            let p = self.vertices[*self.anchors.get(key)?];
            a.curve.param(p)?;
            b.curve.param(p)?;
            return Some(p);
        }
        // Older files could record an incidental third curve's endpoint. Recover
        // from the two saved boundary curves only when they have one junction.
        let hits = intersections(&a.curve, &b.curve).ok()?;
        match hits.as_slice() {
            [p] => Some(*p),
            _ => None,
        }
    }

    pub(crate) fn straight_boundary(&self, spans: &[[String; 3]]) -> bool {
        spans.iter().all(|[key, _, _]| {
            self.edges
                .iter()
                .any(|edge| edge.key == *key && matches!(edge.curve, Curve::Line(..)))
        })
    }

    pub fn resolve(&self, boundary: &Boundary) -> Result<Vec<Vec<Point>>, String> {
        let missing = || "Selected face no longer matches — reselect face".to_owned();
        let mut paths = Vec::new();
        let mut spans = Vec::new();
        if boundary.iter().map(Vec::len).sum::<usize>() > 1024 {
            return Err("Selection exceeds the sketch boundary limit".into());
        }
        for (i, path) in boundary.iter().enumerate() {
            let mut sampled = Vec::new();
            let mut first = None;
            let mut last = None;
            let curves = path
                .iter()
                .map(|[edge, _, _]| {
                    self.edges
                        .iter()
                        .find(|e| !e.construction && e.key == *edge)
                        .ok_or_else(missing)
                })
                .collect::<Result<Vec<_>, _>>()?;
            for (j, [_, from, to]) in path.iter().enumerate() {
                let current = curves[j];
                let prev = curves[(j + curves.len() - 1) % curves.len()];
                let next = curves[(j + 1) % curves.len()];
                let curve = &current.curve;
                let a = self
                    .resolve_anchor(from, prev, current)
                    .ok_or_else(missing)?;
                let b = self.resolve_anchor(to, current, next).ok_or_else(missing)?;
                if last.is_some_and(|p| !near(p, a)) || near(a, b) {
                    return Err(missing());
                }
                let t = curve.param(a).ok_or_else(missing)?;
                let u = curve.param(b).ok_or_else(missing)?;
                first.get_or_insert(a);
                last = Some(b);
                let segment = curve.span(t, u);
                for (other, pi, si) in &spans {
                    let adjacent = *pi == i && (*si + 1 == j || (*si == 0 && j + 1 == path.len()));
                    for p in intersections(&segment, other).map_err(|_| missing())? {
                        let endpoint = |curve: &Curve| {
                            [curve.at(0.), curve.at(1.)].into_iter().any(|q| near(p, q))
                        };
                        if !adjacent || !endpoint(&segment) || !endpoint(other) {
                            return Err(missing());
                        }
                    }
                }
                spans.push((segment, i, j));
                sampled.extend(curve.sample(t, u));
            }
            if !matches!((first,last),(Some(a),Some(b)) if near(a,b)) || area(&sampled).abs() <= EPS
            {
                return Err(missing());
            }
            paths.push(sampled);
        }
        if paths.is_empty() {
            return Err(missing());
        }
        Ok(paths)
    }
}

fn area(points: &[Point]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&a, &b)| cross(a, b))
        .sum::<f64>()
        * 0.5
}

pub fn contains(points: &[Point], [x, y]: Point) -> bool {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .filter(|&(&[a, b], &[c, d])| (b > y) != (d > y) && x < (c - a) * (y - b) / (d - b) + a)
        .count()
        % 2
        == 1
}

pub(crate) fn rectangle_bounds(path: &[Point], origin: Point) -> Option<[f64; 4]> {
    let [min, max] = path.iter().fold(
        [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]],
        |[lo, hi], point| {
            [
                std::array::from_fn(|i| lo[i].min(point[i])),
                std::array::from_fn(|i| hi[i].max(point[i])),
            ]
        },
    );
    let [w, h] = sub(max, min);
    if w <= EPS || h <= EPS {
        return None;
    }
    let mut twice_area = 0.;
    for (&a, &b) in path.iter().zip(path.iter().cycle().skip(1)) {
        let [dx, dy] = sub(b, a);
        if dx.abs() > EPS && dy.abs() > EPS {
            return None;
        }
        twice_area += cross(sub(a, min), sub(b, min));
    }
    ((twice_area.abs() * 0.5 - w * h).abs() <= w * h * EPS).then_some([
        origin[0] + min[0],
        origin[1] + min[1],
        w,
        h,
    ])
}

pub(crate) fn one_connected_profile(paths: &[Vec<Point>]) -> bool {
    // At even nesting depth a loop starts a solid island; at odd depth it cuts a hole.
    paths
        .iter()
        .enumerate()
        .filter(|(index, path)| {
            paths
                .iter()
                .enumerate()
                .filter(|(other, outer)| index != other && contains(outer, path[0]))
                .count()
                .is_multiple_of(2)
        })
        .take(2)
        .count()
        == 1
}

pub(crate) fn polygon(paths: &[Vec<Point>]) -> String {
    let points = paths
        .iter()
        .flatten()
        .map(|[x, y]| format!("[{x},{y}]"))
        .collect::<Vec<_>>()
        .join(",");
    let mut offset = 0;
    let paths = paths
        .iter()
        .map(|path| {
            let indices = (offset..offset + path.len())
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",");
            offset += path.len();
            format!("[{indices}]")
        })
        .collect::<Vec<_>>()
        .join(",");
    format!("polygon(points=[{points}], paths=[{paths}]);")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIVIDER: &str = ", divider: line({ from: [-8,0], to: [8,0] })";
    const SNAP_SOURCE: &str = r#"// scadence-model:1
const width = 20;
const guideY = 3;
const fromY = 5;
const profile = sketch({ drawings: {
    panel: rectangle({ at: [0,0], size: [width,10] }),
    opening: slot({ at: [4,5], width: 6, length: 10, angle: 0 }),
    guide: line({ from: [-5,guideY], to: [24,guideY], construction: true }),
    probe: line({ from: [8,fromY], to: [8,11], construction: true })
} });"#;

    #[test]
    fn snap_sites_have_stable_kinds_and_use_fixed_points_for_multiple_crossings() {
        let source = SNAP_SOURCE.replace("fromY = 5", "fromY = 0");
        let out = crate::render_model(&source, None).result.unwrap();
        let sites = out.outline[0].topology.as_ref().unwrap().snap_sites();
        let check = |point, kind| {
            let matches: Vec<_> = sites
                .iter()
                .filter(|site| near(site.point, point))
                .collect();
            assert_eq!(matches.len(), 1, "{point:?}");
            assert_eq!(matches[0].kind, kind);
            &matches[0].source
        };
        assert_eq!(
            check([20., 0.], SnapKind::Endpoint),
            "{ edge: \"panel.bottom\", t: 1 }"
        );
        assert_eq!(
            check([10., 0.], SnapKind::Midpoint),
            "{ edge: \"panel.bottom\", t: 0.5 }"
        );
        assert_eq!(check([10., 5.], SnapKind::Center), "{ center: \"panel\" }");
        assert_eq!(
            check([6., 5.], SnapKind::Center),
            "{ center: \"opening.end\" }"
        );
        assert_eq!(
            check([0., 3.], SnapKind::Intersection),
            "{ intersection: [\"guide.line\", \"panel.left\"] }"
        );
        let y = 5. + 5_f64.sqrt();
        assert!(check([8., y], SnapKind::FixedIntersection).starts_with("[8,"));
    }

    #[test]
    fn line_links_follow_resize_and_diagnose_a_lost_or_ambiguous_intersection() {
        let linked = SNAP_SOURCE.replace("} });", r#", linked: line({ from: { center: "panel" }, to: { intersection: ["panel.left", "guide.line"] } }) } });"#);
        for (source, x, y) in [
            (&linked, 10., 3.),
            (
                &linked
                    .replace("width = 20", "width = 28")
                    .replace("guideY = 3", "guideY = 4"),
                14.,
                4.,
            ),
        ] {
            let out = crate::render_model(source, None).result.unwrap();
            let line = out.outline[0].open_lines.last().unwrap();
            assert_eq!(line, &[[x, 5., 0.], [0., y, 0.]]);
        }
        let lost = linked.replace("guideY = 3", "guideY = 12");
        assert!(
            crate::render_model(&lost, None)
                .result
                .unwrap_err()
                .contains("no longer has one crossing")
        );
        let one = linked.replace(
            "\"panel.left\", \"guide.line\"",
            "\"opening.end\", \"probe.line\"",
        );
        assert!(crate::render_model(&one, None).result.is_ok());
        let two = one.replace("fromY = 5", "fromY = 0");
        assert!(
            crate::render_model(&two, None)
                .result
                .unwrap_err()
                .contains("no longer has one crossing")
        );
        let missing = linked.replace("center: \"panel\"", "center: \"missing\"");
        assert!(
            crate::render_model(&missing, None)
                .result
                .unwrap_err()
                .contains("Linked center missing")
        );
    }
    fn slot(w: i32, extras: &str) -> String {
        format!("// scadence-model:1\nconst width={w};\nconst layout=sketch({{ drawings: {{ opening: slot({{ at:[0,0],width,length:15,angle:90 }}) {extras} }} }});\n").replace("width,length", "width:width,length")
    }

    fn picked(topology: &Topology, p: Point) -> usize {
        topology
            .faces()
            .iter()
            .position(|paths| paths.iter().filter(|path| contains(path, p)).count() % 2 == 1)
            .unwrap()
    }

    #[test]
    fn subdivision_resize_and_removal_keep_only_the_valid_footprint() {
        let without = slot(5, "");
        let before = crate::render_model(&without, None).result.unwrap();
        let whole = before.outline[0]
            .topology
            .as_ref()
            .unwrap()
            .boundary(&BTreeSet::from([0]))
            .unwrap();
        let with = slot(5, DIVIDER);
        let after = crate::render_model(&with, None).result.unwrap();
        let topology = after.outline[0].topology.as_ref().unwrap();
        assert_eq!(topology.faces().len(), 2);
        let half = topology
            .boundary(&BTreeSet::from([picked(topology, [0., 4.])]))
            .unwrap();
        assert_eq!(topology.boundary(&BTreeSet::from([0, 1])).unwrap(), whole);
        assert!(topology.resolve(&whole).is_ok());
        let ops = format!(
            "const whole=extrude({},{{distance:5}});\nconst half=extrude({},{{distance:6}});\nconst copies=pattern(half,{{type:\"linear\",x:{{count:2,spacing:20}}}});\n",
            selection_source("layout", &whole),
            selection_source("layout", &half)
        );
        let base = crate::render_model(&format!("{with}{ops}"), None)
            .result
            .unwrap();
        let resized = crate::render_model(&format!("{}{ops}", slot(8, DIVIDER)), None)
            .result
            .unwrap();
        assert!(base.step_issues.is_empty() && resized.step_issues.is_empty());
        for (binding, x) in [("whole", 4.0), ("copies", 24.0)] {
            let bounds = |output: &crate::Rendered| {
                output
                    .bodies
                    .iter()
                    .find(|(id, _)| id == binding)
                    .unwrap()
                    .1
                    .positions
                    .iter()
                    .map(|p| p[0])
                    .reduce(f32::max)
                    .unwrap()
            };
            assert!(bounds(&base) < bounds(&resized));
            assert_eq!(bounds(&resized), x);
        }
        let removed = crate::render_model(&format!("{}{ops}", slot(8, "")), None)
            .result
            .unwrap();
        assert!(removed.outline[0].open_lines.is_empty());
        assert_eq!(removed.bodies.len(), 1);
        assert_eq!(removed.bodies[0].0, "whole");
        assert!(!removed.step_issues["half"].blocked);
        assert!(removed.step_issues["copies"].blocked);
        let open = crate::render_model(&slot(5, &DIVIDER.replace("[8,0]", "[0,0]")), None)
            .result
            .unwrap();
        assert_eq!(open.outline[0].topology.as_ref().unwrap().faces().len(), 1);
    }

    #[test]
    fn legacy_junction_is_not_guessed_when_two_intersections_fit() {
        let topo = Topology::build(
            vec![
                Edge {
                    key: "crown.arc".into(),
                    curve: Curve::Arc {
                        center: [0., 0.],
                        radius: 2.,
                        start: 0.,
                        sweep: std::f64::consts::PI,
                    },
                    construction: false,
                },
                Edge {
                    key: "probe.line".into(),
                    curve: Curve::Line([-4., 0.], [4., 0.]),
                    construction: false,
                },
            ],
            BTreeMap::new(),
        )
        .unwrap();
        let [a, b] = topo.edges.as_slice() else {
            unreachable!()
        };
        assert_eq!(topo.resolve_anchor("unused.line@0", a, b), None);
        assert_eq!(
            topo.resolve_anchor("crown.arc&probe.line:0/2", a, b),
            Some([2., 0.])
        );
    }

    #[test]
    fn saved_boundary_uses_its_own_curves_not_a_line_snapped_to_the_corner() {
        let source = |directions, extra: &str| {
            format!(
                "// scadence-model:1\nconst profile=sketch({{plane:plane({{origin:[0,0,0],directions:{directions}}}),drawings:{{{extra}left:line({{from:[0,0],to:[0,20]}}), diagonal:line({{from:[0,20],to:[20,0]}}), base:line({{from:[20,0],to:[0,0]}})}}}});\n"
            )
        };
        let render = |source: &str| crate::render_model(source, None).result.unwrap();
        for (directions, cutter) in [
            ("XY_DIRECTIONS", "at:[3,3,-1],size:[3,3,7]"),
            ("XZ_DIRECTIONS", "at:[3,-6,3],size:[3,7,3]"),
            ("YZ_DIRECTIONS", "at:[-1,3,3],size:[7,3,3]"),
        ] {
            let normal = source(directions, "");
            let with = source(directions, "aaa:line({from:[0,0],to:[-5,-5]}),");
            let picked_boundary = |source: &str| {
                let result = render(source);
                let topo = result.outline[0].topology.as_ref().unwrap();
                topo.boundary(&BTreeSet::from([picked(topo, [4., 4.])]))
                    .unwrap()
            };
            let boundary = picked_boundary(&normal);
            assert_eq!(picked_boundary(&with), boundary);
            let mut legacy = boundary.clone();
            for id in legacy.iter_mut().flatten().flat_map(|span| &mut span[1..]) {
                if id == "base.line@1" {
                    *id = "aaa.line@0".into();
                }
            }
            assert_ne!(legacy, boundary);
            let history = |source: &str, paths: &Boundary| {
                format!(
                    "{source}const prism=extrude({},{{distance:5}});\nconst cutter=box({{{cutter}}});\nconst drilled=subtract(prism,cutter);",
                    selection_source("profile", paths)
                )
            };
            let before = render(&history(&with, &legacy));
            let after = render(&history(&normal, &legacy));
            assert!(
                before.step_issues.is_empty() && after.step_issues.is_empty(),
                "{:?}",
                after.step_issues
            );
            let mesh = |r: crate::Rendered| {
                r.bodies
                    .into_iter()
                    .find(|(id, _)| id == "prism")
                    .unwrap()
                    .1
            };
            assert_eq!(mesh(before).positions, mesh(after).positions);
            let broken = normal.replace("from:[0,20]", "from:[1,20]");
            let broken = render(&history(&broken, &legacy));
            assert!(!broken.step_issues["prism"].blocked && broken.step_issues["drilled"].blocked);
        }
    }

    #[test]
    fn nested_boundaries_preserve_holes_and_allow_filling_one() {
        let source = "// scadence-model:1\nconst layout=sketch({drawings:{panel:rectangle({at:[0,0],size:[50,30]}),a:slot({at:[12,15],width:5,length:15,angle:90}),b:slot({at:[32,15],width:5,length:15,angle:90})}});\n";
        let result = crate::render_model(source, None).result.unwrap();
        let topology = result.outline[0].topology.as_ref().unwrap();
        assert_eq!(topology.faces().len(), 3);
        let panel = picked(topology, [5., 5.]);
        let a = picked(topology, [12., 15.]);
        let holes = topology.boundary(&BTreeSet::from([panel])).unwrap();
        let one = topology.boundary(&BTreeSet::from([panel, a])).unwrap();
        assert_eq!(holes.len(), 3);
        assert_eq!(one.len(), 2);
        let source = format!(
            "{source}const board=extrude({},{{distance:3}});\n",
            selection_source("layout", &one)
        );
        let full = crate::render_model(&source, None).result.unwrap();
        assert!(full.step_issues.is_empty());
        let mesh = &full.bodies[0].1;
        let inside = |x: f64| {
            mesh.indices.as_chunks::<3>().0.iter().any(|ids| {
                let p = ids.map(|i| mesh.positions[i as usize]);
                p.iter().all(|v| v[2] == 3.)
                    && contains(
                        &p.map(|[x, y, _]| [f64::from(x), f64::from(y)]),
                        [x + 0.13, 15.17],
                    )
            })
        };
        assert!(inside(12.) && !inside(32.));
    }
}
