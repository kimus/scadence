use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use scadence_openscad::{
    SketchOutline,
    model::{
        Drawing, LineEnd, Sketch,
        face::{self, Boundary, Point, Topology},
        sketch_constraints::Kind,
    },
};
use serde_json::{Value, json};

use super::command;

pub(in super::super) fn selected_regions(
    outlines: &[SketchOutline],
    sketch: &Sketch,
    boundary: &Boundary,
) -> Result<Vec<Point>, String> {
    let topology = outlines
        .iter()
        .find(|outline| outline.id == sketch.item.id)
        .and_then(|outline| outline.topology.as_ref())
        .ok_or("selected profile has no solved topology")?;
    let saved = topology.resolve(boundary)?;
    let mut ids = BTreeSet::new();
    let mut points = Vec::new();
    for (index, rings) in topology.faces().into_iter().enumerate() {
        let Some(point) = witness(&rings) else {
            continue;
        };
        if inside(&saved, point) {
            ids.insert(index);
            points.push(point);
        }
    }
    // Never use a witness to guess a different region when a stored boundary is stale.
    let rebuilt = topology.resolve(&topology.boundary(&ids)?)?;
    if saved.len() != rebuilt.len()
        || !saved
            .iter()
            .all(|ring| rebuilt.iter().any(|other| same_ring(ring, other)))
    {
        return Err(
            "The selected boundary does not match complete current sketch regions — reselect face"
                .into(),
        );
    }
    Ok(points)
}

fn inside(rings: &[Vec<Point>], point: Point) -> bool {
    rings
        .iter()
        .filter(|ring| face::contains(ring, point))
        .count()
        % 2
        == 1
}

fn same_ring(a: &[Point], b: &[Point]) -> bool {
    let near = |a: Point, b: Point| (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-7;
    a.len() == b.len()
        && b.iter().enumerate().any(|(start, p)| {
            near(a[0], *p)
                && [false, true].into_iter().any(|reverse| {
                    a.iter().enumerate().all(|(offset, p)| {
                        let index = if reverse {
                            start + b.len() - offset
                        } else {
                            start + offset
                        };
                        near(*p, b[index % b.len()])
                    })
                })
        })
}

fn witness(loops: &[Vec<Point>]) -> Option<Point> {
    let (lo, hi) = loops.iter().flatten().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                std::array::from_fn(|i| lo[i].min(p[i])),
                std::array::from_fn(|i| hi[i].max(p[i])),
            )
        },
    );
    // A witness is only a way to ask SolidCraft for the already selected region, not a saved reference.
    for i in 0..12 {
        for j in 0..12 {
            let p = [i, j].map(|n| (f64::from(n) + 0.5) / 12.);
            let p = [0, 1].map(|i| lo[i] + p[i] * (hi[i] - lo[i]));
            if inside(loops, p) {
                return Some(p);
            }
        }
    }
    None
}

pub(super) fn drawings(
    sketch: &Sketch,
    single: Option<usize>,
    topology: Option<&Topology>,
    expr: impl Fn(Range<usize>) -> Result<Value, String>,
    number: impl Fn(Range<usize>) -> Result<f64, String>,
    commands: &mut Vec<Value>,
) -> Result<(), String> {
    let mut keys = BTreeMap::new();
    let mut positions = BTreeMap::new();
    let mut lines = 0;
    let mut circles = 0;
    let mut arcs = 0;
    for (i, (key, drawing)) in sketch.keys.iter().zip(&sketch.drawings).enumerate() {
        if single.is_some_and(|single| i != single) {
            continue;
        }
        let id = match drawing {
            Drawing::Line {
                ends, construction, ..
            } => {
                lines += 1;
                let id = format!("l{lines}");
                let point = |[x, y]: [Range<usize>; 2]| -> Result<_, String> {
                    Ok([number(x)?, number(y)?])
                };
                let points = if let [LineEnd::Point(a), LineEnd::Point(b)] = ends {
                    [point(a.clone())?, point(b.clone())?]
                } else {
                    topology
                        .and_then(|topology| topology.sketch_line(key))
                        .ok_or_else(|| format!("{key}: linked endpoints need a solved sketch"))?
                };
                positions.insert(format!("{id}.start"), points[0]);
                positions.insert(format!("{id}.end"), points[1]);
                commands.push(command("sketch.line", json!({"ids":[id],"points":points,"connect":false,"infer":false,"construction":construction})));
                id
            }
            Drawing::Circle { fields } => {
                circles += 1;
                let id = format!("c{circles}");
                let [x, y, radius] = fields.clone();
                let center = [number(x)?, number(y)?];
                positions.insert(format!("{id}.center"), center);
                commands.push(command(
                    "sketch.circle.center",
                    json!({"id":id,"center":center,"radius":number(radius)?,"connect":false}),
                ));
                id
            }
            Drawing::Rectangle {
                fields,
                radius,
                direction,
            } => {
                let [x, y, w, h] = fields.clone();
                let p0 = [number(x)?, number(y)?];
                let [w, h] = [number(w)?, number(h)?];
                if w <= 0. || h <= 0. {
                    return Err(format!("{key}: invalid rectangle size"));
                }
                let p1 = [
                    p0[0] + w * f64::from(direction[0]),
                    p0[1] + h * f64::from(direction[1]),
                ];
                let mut params = json!({"p0":p0,"p1":p1,"connect":false});
                let radius = radius.clone().map(&number).transpose()?.unwrap_or(0.);
                let cmd = if radius == 0. {
                    "sketch.rectangle.two_point"
                } else {
                    arcs += 4;
                    params["radius"] = json!(radius);
                    "sketch.rectangle.rounded"
                };
                lines += 4;
                commands.push(command(cmd, params));
                continue;
            }
            Drawing::Slot { fields } => {
                let [x, y, w, l, angle] = fields.clone();
                let center = [number(x)?, number(y)?];
                let (width, length) = (number(w)?, number(l)?);
                if length < width || width <= 0. {
                    return Err(format!("{key}: invalid slot size"));
                }
                if length == width {
                    circles += 1;
                    commands.push(command(
                        "sketch.circle.center",
                        json!({"center":center,"radius":width/2.,"connect":false}),
                    ));
                } else {
                    let (dy, dx) = number(angle)?.to_radians().sin_cos();
                    let point = |side: f64| {
                        [
                            center[0] + side * dx * length / 2.,
                            center[1] + side * dy * length / 2.,
                        ]
                    };
                    commands.push(command(
                        "sketch.slot.overall",
                        json!({"p0":point(-1.),"p1":point(1.),"width":width,"connect":false}),
                    ));
                    // Reserve the generated curves so later authored ids cannot alias them.
                    lines += 4;
                    arcs += 2;
                }
                continue;
            }
            Drawing::Arc { fields, clockwise } => {
                arcs += 1;
                let id = format!("a{arcs}");
                let [x, y, ax, ay, bx, by] = fields.clone();
                let (center, start, end) = (
                    [number(x)?, number(y)?],
                    [number(ax)?, number(ay)?],
                    [number(bx)?, number(by)?],
                );
                positions.insert(format!("{id}.center"), center);
                positions.insert(format!("{id}.start"), start);
                positions.insert(format!("{id}.end"), end);
                commands.push(command("sketch.arc.center_point", json!({"id":id,"center":center,"start":start,"end":end,"clockwise":clockwise,"connect":false})));
                id
            }
        };
        keys.insert(key.as_str(), id);
    }
    let mut dimensions = BTreeMap::<(&str, String), usize>::new();
    for relation in &sketch.constraints {
        let refs = relation
            .refs
            .iter()
            .map(|reference| {
                let (key, suffix) = reference.split_once('.').unwrap_or((reference, ""));
                let id = keys
                    .get(key)
                    .ok_or_else(|| format!("missing sketch reference {reference}"))?;
                Ok(match suffix {
                    "" => id.clone(),
                    "from" => format!("{id}.start"),
                    "to" => format!("{id}.end"),
                    "center" => format!("{id}.center"),
                    _ => return Err(format!("unsupported sketch reference {reference}")),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let value = relation.value.clone().map(&expr).transpose()?;
        let (id, params) = match (relation.kind, refs.as_slice()) {
            (Kind::Fixed, [entity]) => (
                "sketch.constraint.fix",
                json!({"entity":entity,"fixed":true}),
            ),
            (Kind::Horizontal, [line]) => ("sketch.constraint.horizontal", json!({"line":line})),
            (Kind::Vertical, [line]) => ("sketch.constraint.vertical", json!({"line":line})),
            (kind, [a, b]) if !kind.dimension() => {
                commands.push(command(
                    &format!("sketch.constraint.{}", kind.name()),
                    json!({"a":a,"b":b}),
                ));
                continue;
            }
            (kind @ (Kind::OffsetX | Kind::OffsetY), [a, b]) => {
                // SolidCraft measures a magnitude and takes the side from the drawn positions.
                let axis = usize::from(kind == Kind::OffsetY);
                let (Some(a_pos), Some(b_pos), Some(offset)) = (
                    positions.get(a),
                    positions.get(b),
                    value.as_ref().and_then(Value::as_f64),
                ) else {
                    return Err(format!(
                        "{}: only literal offsets between known points are supported",
                        relation.id
                    ));
                };
                if offset != 0. && (b_pos[axis] - a_pos[axis]) * offset <= 0. {
                    return Err(format!(
                        "{}: offset crosses its drawn orientation",
                        relation.id
                    ));
                }
                (
                    "sketch.dimension",
                    json!({"entities":refs,"type":if axis == 0 { "distance_x" } else { "distance_y" },"value":offset.abs(),"scale_sketch":false}),
                )
            }
            (kind @ (Kind::Length | Kind::Radius), [entity]) => {
                let mut driver =
                    json!({"entities":refs,"type":kind.name(),"value":value,"scale_sketch":false});
                let key = (kind.name(), entity.clone());
                if let Some(&first) = dimensions.get(&key) {
                    // Scadence has already validated both authored constraints. SolidCraft only
                    // accepts one driver for this measurement; prefer the editable expression.
                    if driver["value"].is_string()
                        && !commands[first]["params"]["value"].is_string()
                    {
                        commands[first]["params"] = driver;
                    }
                    driver = json!({"entities":refs,"type":kind.name(),"driven":true});
                } else {
                    dimensions.insert(key, commands.len());
                }
                ("sketch.dimension", driver)
            }
            _ => return Err(format!("{}: unsupported constraint form", relation.id)),
        };
        commands.push(command(id, params));
    }
    Ok(())
}
