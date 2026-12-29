use crate::render_model;
use std::collections::BTreeSet;

const BRACKET: &str = include_str!("../../../../../examples/constrained-bracket.scadence");

#[test]
fn bracket_rebuild_preserves_holes_and_region_references() {
    let original = BRACKET.to_owned();
    for (width, source) in [
        (60., original.clone()),
        (84., original.replace("parameter(60", "parameter(84")),
    ] {
        let r = render_model(&source, None).result.unwrap();
        assert!(r.step_issues.is_empty(), "{:?}", r.step_issues);
        assert_eq!(
            r.outline[0]
                .constraints
                .as_ref()
                .unwrap()
                .degrees_of_freedom,
            0
        );
        let topo = r.outline[0].topology.as_ref().unwrap();
        for (reference, x) in [("h1", 12.), ("h2", width - 12.)] {
            let center = topo.constraint_paths(&format!("{reference}.center"))[0][0];
            assert!((center[0] - x).abs() < 1e-6 && (center[1] - 15.).abs() < 1e-6);
            let point = topo.constraint_paths(reference)[0][0];
            assert!(((point[0] - center[0]).hypot(point[1] - center[1]) - 4.).abs() < 1e-6);
        }
        assert!(
            r.bodies
                .iter()
                .any(|(id, mesh)| id == "solid"
                    && mesh.positions.iter().any(|p| p[0] == width as f32))
        );
    }
}

#[test]
fn equal_lines_and_concentric_curves_resolve_without_rewriting_seeds() {
    let source = r#"// scadence-model:1
const s=sketch({drawings:{
    a:line({from:[0,0],to:[8,0],construction:true}),
    b:line({from:[0,2],to:[6,2],construction:true}),
    outer:circle({at:[20,20],radius:7}),
    inner:circle({at:[21,20],radius:3}),
},constraints:{
    origin:fixed({refs:["a.from"]}),
    datum:fixed({refs:["b.from"]}),
    horizontal:horizontal({refs:["a"]}),
    horizontal_b:horizontal({refs:["b"]}),
    size:length({refs:["a"],value:9}),
    equal:equal({refs:["a","b"]}),
    center:fixed({refs:["outer.center"]}),
    concentric:concentric({refs:["outer","inner"]}),
}});
"#;
    let r = render_model(source, None).result.unwrap();
    assert!(r.step_issues.is_empty());
    let outline = &r.outline[0];
    assert_eq!(outline.constraints.as_ref().unwrap().degrees_of_freedom, 2);
    let topo = outline.topology.as_ref().unwrap();
    let end = topo.constraint_paths("b.to")[0][0];
    assert!((end[0] - 9.).abs() < 1e-6 && (end[1] - 2.).abs() < 1e-6);
    for key in ["inner.center", "outer.center"] {
        let c = topo.constraint_paths(key)[0][0];
        assert!((c[0] - 20.).abs() < 1e-6 && (c[1] - 20.).abs() < 1e-6);
    }
}

#[test]
fn conflict_blocks_dependents_but_not_unrelated_solids() {
    let source = BRACKET.replace("    radius: radius", "    impossible: offsetX({refs:[\"right.from\",\"h2.center\"],value:-13}),\n    radius: radius");
    let r = render_model(
        &format!("{source}const other = box({{at:[0,0,0],size:[2,2,2]}});"),
        None,
    )
    .result
    .unwrap();
    assert!(r.step_issues["profile"].message.contains("impossible"));
    assert!(r.step_issues["solid"].blocked);
    assert_eq!(r.failed_bodies, BTreeSet::from(["solid".into()]));
    assert!(r.bodies.iter().any(|(id, _)| id == "other"));
    assert!(!r.bodies.iter().any(|(id, _)| id == "solid"));
}

#[test]
fn conflicted_face_sketch_keeps_its_plane_for_repair() {
    let source = r#"// scadence-model:1
const blank = box({ at:[0,0,0], size:[20,20,4] });
const profile = sketch({ plane:blank.face("top"), drawings:{
    edge: line({from:[0,0],to:[4,0]}),
}, constraints:{
    width: length({refs:["edge"],value:4}),
    impossible: length({refs:["edge"],value:8}),
} });
"#;
    let rendered = render_model(source, None).result.unwrap();
    assert!(rendered.step_issues.contains_key("profile"));
    let outline = &rendered.outline[0];
    assert_eq!(outline.host.as_deref(), Some("blank"));
    assert_eq!(outline.plane.origin, [10., 10., 4.]);
    assert!(outline.topology.is_none() && outline.open_lines.is_empty());
}

#[test]
fn tangent_arc_solves_and_reports_redundant_and_missing_references() {
    let source = r#"// scadence-model:1
const r = 8;
const s = sketch({drawings:{
    baseline: line({from:[-10,0],to:[10,0],construction:true}),
    curve: arc({at:[0,5],from:[0,0],to:[5,5]}),
},constraints:{
    a: fixed({refs:["baseline.from"]}), b: fixed({refs:["baseline.to"]}),
    x: offsetX({refs:["baseline.from","curve.center"],value:10}),
    start: vertical({refs:["curve.center","curve.from"]}),
    end: horizontal({refs:["curve.center","curve.to"]}),
    radius: radius({refs:["curve"],value:r}),
    tangent: tangent({refs:["baseline","curve"]}),
    duplicate: radius({refs:["curve"],value:r}),
}});
"#;
    for factor in [1., 2.] {
        let scale = source.replace("const r = 8", &format!("const r = {}", 8. * factor));
        let result = render_model(&scale, None).result.unwrap();
        assert!(result.step_issues.is_empty(), "{:?}", result.step_issues);
        let outline = &result.outline[0];
        let center = outline
            .topology
            .as_ref()
            .unwrap()
            .constraint_paths("curve.center")[0][0];
        assert!((center[1] - 8. * factor).abs() < 1e-6);
        assert!(
            outline
                .constraints
                .as_ref()
                .unwrap()
                .redundant
                .contains(&"duplicate".into())
        );
    }
    let result = render_model(
        &source.replace("\"baseline\",\"curve\"", "\"wrong\",\"curve\""),
        None,
    )
    .result
    .unwrap();
    assert!(result.step_issues["s"].message.contains("wrong"));
}
