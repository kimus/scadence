use serde_json::{Value, json};
use sketch_solver::{Along, Constraint as C, Pair, Sketch, Source, Status};
use std::{collections::BTreeMap, hint::black_box, time::Instant};

fn point(id: &str, x: f64, y: f64, fixed: bool) -> Value {
    json!({"type":"point", "id":id, "x":x, "y":y, "fixed":fixed})
}
fn line(id: &str, a: &str, b: &str) -> Value {
    json!({"type":"line", "id":id, "p1_id":a, "p2_id":b})
}
fn along(axis: &str, id: &str, a: &str, b: &str, value: f64) -> Value {
    json!({"type":axis, "id":id, "a":a, "b":b, "value":value})
}

fn bracket(width: f64, extra: Option<f64>) -> Vec<Value> {
    let mut p = vec![
        point("bl", 0., 0., true),
        point("br", 60., 0., false),
        point("tr", 60., 35., false),
        point("tl", 0., 35., false),
        point("left", 12., 15., false),
        point("right", 48., 15., false),
        line("bottom", "bl", "br"),
        line("right_edge", "br", "tr"),
        line("top", "tr", "tl"),
        line("left_edge", "tl", "bl"),
        json!({"type":"circle","id":"l_hole","c_id":"left","radius":4.,"fixed":false}),
        json!({"type":"circle","id":"r_hole","c_id":"right","radius":4.,"fixed":false}),
        json!({"type":"horizontal","id":"bottom_h","line":"bottom"}),
        json!({"type":"horizontal","id":"top_h","line":"top"}),
        json!({"type":"vertical","id":"left_v","line":"left_edge"}),
        json!({"type":"vertical","id":"right_v","line":"right_edge"}),
        along("horizontal_distance", "width", "bl", "br", width),
        along("vertical_distance", "height", "bl", "tl", 35.),
        along("horizontal_distance", "left_x", "bl", "left", 12.),
        along("horizontal_distance", "right_x", "br", "right", -12.),
        along("vertical_distance", "left_y", "bl", "left", 15.),
        along("vertical_distance", "right_y", "br", "right", 15.),
        json!({"type":"radius","id":"hole_radius","curve":"l_hole","value":4.}),
        json!({"type":"equal","id":"match_radius","a":"l_hole","b":"r_hole"}),
    ];
    if let Some(value) = extra {
        p.push(along(
            "horizontal_distance",
            "second_right_x",
            "br",
            "right",
            value,
        ));
    }
    p
}

fn tangent(radius: f64) -> Vec<Value> {
    vec![
        point("a", -10., 0., true),
        point("b", 10., 0., true),
        point("center", 0., 5., false),
        point("start", 0., 0., false),
        point("end", 5., 5., false),
        line("baseline", "a", "b"),
        json!({"type":"arc","id":"arc","c_id":"center","start_id":"start","end_id":"end",
              "radius":5.,"start_angle":-std::f64::consts::FRAC_PI_2,"end_angle":0.,"fixed":false}),
        along("horizontal_distance", "center_x", "a", "center", 10.),
        along("horizontal_distance", "start_x", "center", "start", 0.),
        along("vertical_distance", "end_y", "center", "end", 0.),
        json!({"type":"radius","id":"arc_radius","curve":"arc","value":radius}),
        json!({"type":"tangent","id":"tangent","a":"baseline","b":"arc"}),
    ]
}

#[derive(Debug, PartialEq)]
struct ResultSnapshot {
    solved: bool,
    dof: usize,
    points: BTreeMap<String, [f64; 2]>,
    radii: BTreeMap<String, f64>,
    redundant: Vec<String>,
    conflicts: Vec<String>,
    flipped: bool,
}

fn neo(parts: &[Value]) -> ResultSnapshot {
    let mut sketch = Sketch::new();
    let mut entities = BTreeMap::new();
    let mut constraint_names = BTreeMap::new();
    for p in parts {
        let s = |k: &str| p[k].as_str().unwrap();
        let n = |k: &str| p[k].as_f64().unwrap();
        let e = |k: &str| entities[s(k)];
        let id = s("id");
        let c = match s("type") {
            "point" => {
                let entity = sketch.point(Some([n("x"), n("y")])).unwrap();
                entities.insert(id, entity);
                if p["fixed"] == true {
                    C::Fix { entity, at: None }
                } else {
                    continue;
                }
            }
            "line" => {
                entities.insert(id, sketch.line(e("p1_id"), e("p2_id")).unwrap());
                continue;
            }
            "circle" => {
                entities.insert(id, sketch.circle(e("c_id"), Some(n("radius"))).unwrap());
                continue;
            }
            "arc" => {
                entities.insert(
                    id,
                    sketch
                        .arc(e("c_id"), e("start_id"), e("end_id"), false)
                        .unwrap(),
                );
                continue;
            }
            "horizontal" => C::Horizontal(Pair::Line(e("line"))),
            "vertical" => C::Vertical(Pair::Line(e("line"))),
            "horizontal_distance" | "vertical_distance" => C::Distance {
                a: e("a"),
                b: e("b"),
                value: n("value"),
                along: if s("type") == "horizontal_distance" {
                    Along::X
                } else {
                    Along::Y
                },
            },
            "radius" => C::Radius {
                curve: e("curve"),
                value: n("value"),
            },
            "equal" => C::Equal(e("a"), e("b")),
            "tangent" => C::Tangent(e("a"), e("b")),
            kind => panic!("unsupported fixture operand: {kind}"),
        };
        constraint_names.insert(sketch.add(c).unwrap().index(), id);
    }
    let r = sketch.solve();
    let name = |s: Source| match s {
        Source::Constraint(id) => constraint_names[&id.index()].to_owned(),
        Source::Arc(_) => "arc intrinsic".into(),
    };
    ResultSnapshot {
        solved: r.status == Status::Solved,
        dof: r.dof,
        points: entities
            .iter()
            .filter_map(|(&k, &v)| r.point(v).map(|p| (k.into(), p)))
            .collect(),
        radii: entities
            .iter()
            .filter_map(|(&k, &v)| r.radius(v).map(|p| (k.into(), p)))
            .collect(),
        redundant: r.redundant.iter().map(|d| name(d.source)).collect(),
        conflicts: r
            .conflicts
            .iter()
            .flat_map(|d| std::iter::once(d.source).chain(d.with.iter().copied()))
            .map(name)
            .collect(),
        flipped: !r.flipped.is_empty(),
    }
}

fn acs(parts: &[Value]) -> ResultSnapshot {
    let req = json!({"version":1,"primitives":parts});
    let r: Value =
        serde_json::from_str(&acs::sketch_solve::solve_sketch_json(&req.to_string()).unwrap())
            .unwrap();
    let entries = r["primitives"].as_array().unwrap();
    let strings = |key| serde_json::from_value(r[key].clone()).unwrap();
    ResultSnapshot {
        solved: r["status"] == "converged",
        dof: r["dof"].as_u64().unwrap() as usize,
        points: entries
            .iter()
            .filter(|v| v["type"] == "point")
            .map(|v| {
                (
                    v["id"].as_str().unwrap().into(),
                    [v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap()],
                )
            })
            .collect(),
        radii: entries
            .iter()
            .filter_map(|v| {
                v["radius"]
                    .as_f64()
                    .map(|n| (v["id"].as_str().unwrap().into(), n))
            })
            .collect(),
        redundant: strings("redundant"),
        conflicts: strings("conflicting"),
        flipped: false,
    }
}

fn near(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

fn main() {
    for (name, solve) in [
        ("sketch-solver", neo as fn(&[Value]) -> ResultSnapshot),
        ("acs-solver", acs),
    ] {
        let normal = bracket(84., None);
        let result = solve(&normal);
        let change = solve(&bracket(60., None));
        let redundant = solve(&bracket(84., Some(-12.)));
        let conflict = solve(&bracket(84., Some(-13.)));
        let arc = solve(&tangent(8.));
        let bits_same = (0..20).all(|_| {
            format!("{:?}", solve(&normal)) == format!("{result:?}")
                && format!("{:?}", solve(&tangent(8.))) == format!("{arc:?}")
        });
        let shape = |r: &ResultSnapshot, width: f64| {
            r.solved
                && r.dof == 0
                && near(r.points["br"][0], width)
                && near(r.points["tr"][1], 35.)
                && near(r.points["left"][0], 12.)
                && near(r.points["right"][0], width - 12.)
                && near(r.points["left"][1], 15.)
                && near(r.points["right"][1], 15.)
                && near(r.radii["l_hole"], 4.)
                && near(r.radii["r_hole"], 4.)
        };
        let bracket_ok = shape(&change, 60.) && shape(&result, 84.);
        let arc_ok = arc.solved
            && !arc.flipped
            && near(arc.points["center"][1], 8.)
            && near(arc.points["start"][1], 0.)
            && near(arc.points["end"][0], 8.)
            && near(arc.radii["arc"], 8.);
        let redundancy_ok =
            redundant.solved && redundant.redundant.contains(&"second_right_x".into());
        let conflict_ok = !conflict.solved
            && conflict.conflicts.contains(&"second_right_x".into())
            && conflict.conflicts.contains(&"right_x".into());
        let mut us = Vec::new();
        for _ in 0..250 {
            let now = Instant::now();
            black_box(solve(black_box(&normal)));
            us.push(now.elapsed().as_secs_f64() * 1e6);
        }
        us.sort_by(f64::total_cmp);
        println!(
            "{name}: bracket={bracket_ok} arc={arc_ok} redundant={redundancy_ok} conflict={conflict_ok} repeatable={bits_same}; bracket p50={:.0}us p95={:.0}us; diagnostic ids redundant={:?} conflicts={:?}",
            us[125], us[237], redundant.redundant, conflict.conflicts
        );
        if !bracket_ok {
            println!("  resized bracket: {result:?}");
        }
        if !arc_ok {
            println!("  tangent arc: {arc:?}");
        }
        if name == "sketch-solver" {
            assert!(bracket_ok && arc_ok && redundancy_ok && conflict_ok && bits_same);
        }
    }
}
