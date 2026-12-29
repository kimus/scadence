use std::f64::consts::FRAC_PI_2;

use super::*;

fn edit_field(t: f64, name: &str, value: &str) -> Events {
    vec![
        tap(t, name),
        json!({"t":t+0.10,"type":"key","name":"a","cmd":true}),
        paste(t + 0.20, value),
        key(t + 0.36, "Enter"),
    ]
}

fn large(ui: &Headless, name: &str, events: &[Value], seconds: f64) -> Tree {
    ui.capture(
        name,
        events,
        seconds,
        Capture {
            size: Some([1440, 900]),
            ..Capture::default()
        },
    )
}

fn sketch_projection(tree: &Tree, center: [f64; 3], radius: f64) -> Projection {
    Projection {
        pitch: -FRAC_PI_2,
        yaw: 0.,
        ..Projection::orbit(tree.rect(), center, radius)
    }
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn constrained_sketches_resize_repair_and_switch_documents() {
    let ui = Headless::new();
    let board = ui.path("bracket.scadence");
    let source = include_str!("../../../../examples/constrained-bracket.scadence");
    let initial = source.replace("    matchRadius: equal({refs:[\"h1\",\"h2\"]}),\n", "");
    fs::write(&board, &initial).unwrap();
    let begin = open(&board);
    let enter = with(
        &begin,
        [
            tap(0.92, "model-item-sketch"),
            tap(1.27, "sketch-constraints-mode"),
        ],
    );
    let probe = large(&ui, "constraint-mode", &enter, 1.65);
    assert!(probe.has_text("Under-constrained"));
    let frame = sketch_projection(&probe, [30., 17.5, 2.5], 30_f64.hypot(17.5).hypot(2.5));
    let holes = with(
        &enter,
        [
            click(1.75, frame.screen([12., 19., 0.])),
            json!({"t":1.96,"hold":"shift"}),
            click(2.12, frame.screen([48., 19., 0.])),
            json!({"t":2.24,"hold":""}),
            tap(2.52, "add-constraint-equal"),
        ],
    );
    let bound = large(
        &ui,
        "equal-holes",
        &with(&holes, [menu(3.10, "file-save")]),
        3.65,
    );
    assert!(bound.has_text("Fully constrained"));
    let saved = fs::read_to_string(&board).unwrap();
    assert!(saved.contains("equal({ refs: [\"h1\", \"h2\"] })"));
    fs::write(&board, &initial).unwrap();
    let undo = large(
        &ui,
        "one-undo",
        &with(
            &holes,
            [
                json!({"t":3.,"type":"key","name":"z","cmd":true}),
                menu(3.45, "file-save"),
            ],
        ),
        3.98,
    );
    assert_eq!(fs::read_to_string(&board).unwrap(), initial);
    assert!(undo.has_text("Under-constrained"));
    fs::write(&board, saved).unwrap();

    let params = with(&begin, [tap(1.12, "model-parameters-toggle")]);
    let changed = large(
        &ui,
        "resize-parameter",
        &with(
            &params,
            edit_field(1.55, "model-parameter-width", "84")
                .into_iter()
                .chain([menu(2.65, "file-save")]),
        ),
        3.25,
    );
    assert!(changed.rendered());
    let after = fs::read_to_string(&board).unwrap();
    assert!(
        after.contains("width = parameter(84,")
            && after.contains("value:width")
            && after.contains("extrude(profile.face")
    );
    let reopened = large(&ui, "reopen-model", &enter, 1.8);
    assert!(reopened.has_text("Fully constrained") && reopened.rendered());
    let bottom = sketch_projection(&reopened, [42., 17.5, 2.5], 42_f64.hypot(17.5).hypot(2.5))
        .screen([42., 0., 0.]);
    let rejected = large(
        &ui,
        "reject-conflict",
        &with(
            &enter,
            [click(1.75, bottom), tap(2.10, "add-constraint-length")]
                .into_iter()
                .chain(edit_field(2.43, "constraint-value", "50"))
                .chain([menu(3.15, "file-save")]),
        ),
        3.66,
    );
    let error = rejected.item("constraint-error")["text"].as_str().unwrap();
    assert!(
        error.contains("did not solve") && error.contains("width"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&board).unwrap(), after);

    let guarded = after.replacen(
        "constraints: {",
        "constraints: {\n    checkWidth: length({refs:[\"bottom\"],value:84}),",
        1,
    );
    fs::write(&board, &guarded).unwrap();
    let fail = with(&params, edit_field(1.55, "model-parameter-width", "85"));
    assert!(large(&ui, "retain-last-good", &fail, 2.85).has_text("Last good preview (stale)"));
    let repaired = large(
        &ui,
        "repair-conflict",
        &with(
            &fail,
            [
                tap(2.42, "model-item-sketch"),
                tap(2.79, "sketch-constraints-mode"),
                tap(3.13, "constraint-row-checkWidth"),
                tap(3.47, "constraint-remove"),
                menu(4.14, "file-save"),
            ],
        ),
        4.72,
    );
    assert!(
        repaired.has_text("Fully constrained")
            && repaired.has_text("Sketch updated · solids rebuild on exit")
    );
    let result = fs::read_to_string(&board).unwrap();
    assert!(!result.contains("checkWidth") && result.contains("parameter(85,"));
    assert!(large(&ui, "rebuild-repaired-bracket", &open(&board), 1.65).rendered());

    let curve = ui.path("arc.scadence");
    let arc_source = r#"// scadence-model:1
const radius = parameter(5, { label: "Radius" });
const profile = sketch({drawings:{
    base:line({from:[-10,0],to:[10,0],construction:true}),
    shoulder:arc({at:[0,5],from:[0,0],to:[5,5]}),
},constraints:{
    a:fixed({refs:["base.from"]}), b:fixed({refs:["base.to"]}),
    x:offsetX({refs:["base.from","shoulder.center"],value:10}),
    start:vertical({refs:["shoulder.center","shoulder.from"]}),
    end:horizontal({refs:["shoulder.center","shoulder.to"]}),
    radius:radius({refs:["shoulder"],value:radius}),
    tangent:tangent({refs:["base","shoulder"]}),
}});
"#;
    fs::write(&curve, arc_source).unwrap();
    let arc = open(&curve);
    let draw = with(&arc, [tap(0.91, "model-item-sketch")]);
    let drawing_board = large(&ui, "sketch-tool-framing", &draw, 1.31);
    let frame = sketch_projection(&drawing_board, [0.; 3], 50.);
    let xy = |x, y| frame.screen([x, y, 0.]);
    large(
        &ui,
        "draw-curves",
        &with(
            &draw,
            [
                tap(1.37, "model-circle"),
                click(1.63, xy(-17., 15.)),
                click(1.90, xy(-12., 15.)),
                tap(2.22, "model-arc"),
                click(2.49, xy(15., 15.)),
                click(2.76, xy(21., 15.)),
                click(3.03, xy(15., 21.)),
                menu(3.45, "file-save"),
            ],
        ),
        4.12,
    );
    let drawn = fs::read_to_string(&curve).unwrap();
    assert!(drawn.contains("circle_1: circle(") && drawn.contains("arc_1: arc("));
    fs::write(&curve, arc_source).unwrap();
    let curved = large(
        &ui,
        "tangent-arc",
        &with(
            &arc,
            [tap(1.03, "model-parameters-toggle")]
                .into_iter()
                .chain(edit_field(1.42, "model-parameter-radius", "8"))
                .chain([
                    tap(2.27, "model-item-sketch"),
                    tap(2.64, "sketch-constraints-mode"),
                    menu(3.10, "file-save"),
                ]),
        ),
        3.63,
    );
    assert!(curved.has_text("Fully constrained"));
    let result = fs::read_to_string(&curve).unwrap();
    assert!(result.contains("parameter(8,") && result.contains("tangent({refs:"));

    fs::write(&board, guarded).unwrap();
    let second_tab = large(
        &ui,
        "switch-during-solve",
        &with(
            &params,
            edit_field(1.44, "model-parameter-width", "85")
                .into_iter()
                .chain([
                    menu(1.98, "file-open"),
                    dialog(2.15, &curve),
                    tap(2.80, "model-item-sketch"),
                    tap(3.12, "sketch-constraints-mode"),
                ]),
        ),
        3.80,
    );
    assert!(second_tab.has_text("Fully constrained"));
    assert!(
        !second_tab.has_text("checkWidth") && !second_tab.has_text("Last good preview (stale)")
    );
}
