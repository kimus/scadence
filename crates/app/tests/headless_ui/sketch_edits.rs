use std::f64::consts::FRAC_PI_2;

use super::*;

fn sketch(drawings: &str) -> String {
    format!("// scadence-model:1\nconst layout = sketch({{ drawings: {{ {drawings} }} }});\n")
}

fn hint(view: &Tree) -> &str {
    view.item("sketch-tool-hint")["text"].as_str().unwrap()
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn line_endpoint_snaps_to_an_edge_and_the_grid() {
    let ui = Headless::new();
    let model = ui.path("edge-grid.scadence");
    let source = sketch("guide: line({ from: [11,-30], to: [11,30] })");
    fs::write(&model, &source).unwrap();
    let open = with(&open(&model), [tap(0.83, "model-item-sketch")]);
    let rect = ui.run("edge-grid-sketch", &open, 1.14).rect();
    let frame = Projection {
        pitch: -FRAC_PI_2,
        yaw: 0.,
        ..Projection::orbit(rect, [0.; 3], 50.)
    };
    for (name, grid_off, expected_y) in [
        ("edge-with-grid", false, 10.),
        ("edge-without-grid", true, 10.7),
    ] {
        fs::write(&model, &source).unwrap();
        let mut steps = open.clone();
        if grid_off {
            steps.push(tap(1.19, "sketch-grid-snap"));
        }
        steps.extend([
            key(1.45, "l"),
            click(1.74, frame.screen([-16., -13., 0.])),
            click(2.07, frame.screen([11.4, 10.7, 0.])),
            menu(2.64, "file-save"),
        ]);
        ui.run(name, &steps, 3.13);
        let saved = fs::read_to_string(&model).unwrap();
        assert!(saved.contains("edge: \"guide.line\""), "{saved}");
        let rendered = scadence_openscad::render_model_sketches(&saved, None)
            .result
            .unwrap();
        let topology = rendered.outline[0].topology.as_ref().unwrap();
        let [_, [x, y]] = topology.sketch_line("line_1").unwrap();
        assert!(
            (x - 11.).abs() < 1e-7 && (y - expected_y).abs() < 1e-4,
            "{name}: endpoint [{x}, {y}]"
        );
    }
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn trim_extend_delete_and_undo_preserve_sketch_references() {
    let ui = Headless::new();
    let model = ui.path("lines.scadence");
    let source = sketch(concat!(
        "bottom: line({ from: [-15,-10], to: [23,-10] }), ",
        "right: line({ from: [15,-10], to: [15,6] }), ",
        "top: line({ from: [15,10], to: [-15,10] }), ",
        "left: line({ from: [-15,10], to: [-15,-10] })"
    ));
    fs::write(&model, &source).unwrap();
    let editing = with(&open(&model), [tap(0.83, "model-item-sketch")]);
    let rect = ui.run("open", &editing, 1.14).rect();
    let frame = Projection {
        pitch: -FRAC_PI_2,
        yaw: 0.,
        ..Projection::orbit(rect, [0.; 3], 50.)
    };
    let xy = |x, y| frame.screen([x, y, 0.]);
    let hover = |t, x, y| {
        let [x, y] = xy(x, y);
        json!({"t":t,"type":"move","x":x,"y":y})
    };
    let read = || fs::read_to_string(&model).unwrap();
    let extending = with(
        &editing,
        [tap(1.23, "model-sketch-extend"), hover(1.53, 15., 5.)],
    );
    assert!(hint(&ui.run("preview-extend", &extending, 1.9)).contains("Click to add"));
    assert_eq!(read(), source);
    let repaired = with(
        &extending,
        [
            click(1.8, xy(15., 5.)),
            key(2.36, "t"),
            hover(2.64, 21., -10.),
        ],
    );
    let ready = ui.run("preview-trim", &repaired, 2.94);
    assert!(hint(&ready).contains("Click to trim"));
    assert!(ready.has_text("Sketch updated · solids rebuild on exit"));
    let extruded = ui.run(
        "extend-trim-extrude",
        &with(
            &repaired,
            [
                click(2.92, xy(21., -10.)),
                tap(3.50, "sketch-exit"),
                click(3.76, xy(0., 0.)),
                tap(4.01, "model-extrude"),
                key(4.56, "Enter"),
                menu(5., "file-save"),
            ],
        ),
        5.55,
    );
    let saved = read();
    assert!(saved.contains("right: line({ from: [15,-10], to: [15,10]"));
    assert!(saved.contains("bottom: line({ from: [-15,-10], to: [15,-10]"));
    assert!(saved.contains("extrude(layout.face(") && extruded.rendered());
    extruded.item("model-item-body");

    fs::write(&model, &source).unwrap();
    ui.run(
        "escape",
        &with(&extending, [key(1.88, "Escape"), menu(2.2, "file-save")]),
        2.6,
    );
    assert_eq!(read(), source);
    ui.run(
        "undo",
        &with(
            &extending,
            [
                click(1.83, xy(15., 5.)),
                json!({"t":2.38,"type":"key","name":"z","cmd":true}),
                menu(2.8, "file-save"),
            ],
        ),
        3.2,
    );
    assert_eq!(read(), source);

    let split_source = sketch(
        "probe: line({ from: [-22,0], to: [22,0] }), panel: rectangle({ at: [-7,-5], size: [14,10] })",
    );
    fs::write(&model, &split_source).unwrap();
    let trim_middle = with(&editing, [key(1.23, "t"), hover(1.53, 0., 0.)]);
    let split = with(
        &trim_middle,
        [click(1.83, xy(0., 0.)), menu(2.38, "file-save")],
    );
    ui.run("split", &split, 2.8);
    let saved = read();
    assert!(saved.contains("probe: line({ from: [-22,0], to: [-7,0] })"));
    assert!(saved.contains("line_1: line({ from: [7,0], to: [22,0] })"));
    assert!(saved.contains("panel: rectangle({ at: [-7,-5], size: [14,10] })"));

    let dependent = split_source.replace(
        " } });",
        ", linked: line({ from: { edge: \"probe.line\", t: 0.1 }, to: [-18,8] }) } });",
    );
    fs::write(&model, dependent).unwrap();
    assert!(hint(&ui.run("dependent-preview", &trim_middle, 1.8)).contains("Affected links"));
    ui.run("dependent", &split, 2.8);
    let saved = read();
    assert!(saved.contains("linked: line({ from: [-17.6,0]"));
    assert!(saved.contains("line_1: line({ from: [7,0], to: [22,0] })"));

    fs::write(&model, sketch("probe: line({ from: [-16,0], to: [-10,0] }), opening: slot({ at: [0,0], width: 4, length: 10, angle: 0 })")).unwrap();
    ui.run(
        "slot-boundary",
        &with(
            &editing,
            [
                tap(1.23, "model-sketch-extend"),
                click(1.75, xy(-10.5, 0.)),
                menu(2.3, "file-save"),
            ],
        ),
        2.8,
    );
    let saved = read();
    assert!(saved.contains("probe: line({ from: [-16,0], to: [-5,0] })"));
    assert!(saved.contains("opening: slot({ at: [0,0], width: 4, length: 10, angle: 0 })"));

    let selectable = sketch(concat!(
        "probe: line({ from: [-22,0], to: [22,0] }), ",
        "spare: line({ from: [-22,8], to: [22,8] }), opening: slot({ at: [0,0], width: 4, length: 10, angle: 90 })"
    ));
    fs::write(&model, &selectable).unwrap();
    let whole = with(&editing, [key(1.2, "t"), hover(1.55, -12., 8.)]);
    assert!(hint(&ui.run("whole-line-preview", &whole, 1.9)).contains("delete this line"));
    ui.run(
        "whole-line-trim",
        &with(&whole, [click(1.87, xy(-12., 8.)), menu(2.4, "file-save")]),
        2.85,
    );
    let saved = read();
    assert!(!saved.contains("spare:") && saved.contains("probe:"));

    fs::write(&model, &selectable).unwrap();
    let deleting = with(
        &editing,
        [
            key(1.2, "v"),
            click(1.45, xy(-12., 0.)),
            json!({"t":1.65,"hold":"shift"}),
            click(1.83, xy(-12., 8.)),
            json!({"t":2.,"hold":""}),
            key(2.16, "Delete"),
        ],
    );
    ui.run(
        "delete-two-lines",
        &with(&deleting, [menu(2.7, "file-save")]),
        3.2,
    );
    let saved = read();
    assert!(
        !saved.contains("probe:") && !saved.contains("spare:") && saved.contains("opening: slot")
    );
    fs::write(&model, &selectable).unwrap();
    ui.run(
        "undo-delete",
        &with(
            &deleting,
            [
                json!({"t":2.65,"type":"key","name":"z","cmd":true}),
                menu(3., "file-save"),
            ],
        ),
        3.45,
    );
    assert_eq!(read(), selectable);
}
