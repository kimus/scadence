use super::*;

#[cfg(all(target_os = "macos", feature = "solidcraft"))]
#[test]
fn solidcraft_is_default_for_native_models_but_not_for_scad() {
    let ui = Headless::new();
    let check = |name, source| {
        let file = ui.path(name);
        fs::write(&file, source).unwrap();
        ui.run(
            name,
            &with(&open(&file), [tap(2.4, "render-log-toggle")]),
            3.7,
        )
    };
    let box_source = "// scadence-model:1\nconst body = box({ size:[4,4,4] });\n";
    let native = check("native.scadence", box_source);
    assert!(native.rendered() && native.has_text("SolidCraft only"));
    let unsupported_source = format!(
        "{box_source}const mesh = importedMesh({{ vertices:[[0,0,0],[1,0,0],[0,1,0],[0,0,1]], faces:[[0,2,1],[0,1,3],[0,3,2],[1,2,3]] }});\nconst result = subtract(body, mesh);\n"
    );
    let unsupported = check("unsupported.scadence", &unsupported_source);
    assert!(
        !unsupported.rendered()
            && unsupported.has_text("SolidCraft:")
            && unsupported.has_text("embedded mesh mesh")
            && !unsupported.has_text("using OpenRSCAD")
    );
    let pegboard =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/pegboard-finished.scadence");
    let board = ui.run(
        "solidcraft-default-pegboard",
        &with(&open(&pegboard), [tap(2.4, "render-log-toggle")]),
        6.,
    );
    assert!(board.rendered() && board.has_text("SolidCraft only"));
    let scad = check("legacy.scad", "module block() { cube(4); } block();");
    assert!(scad.rendered() && !scad.has_text("SolidCraft"));
}

#[cfg(all(target_os = "macos", feature = "solidcraft"))]
#[test]
fn saved_solidcraft_preview_is_reused_and_invalidated_by_an_edit() {
    let ui = Headless::new();
    let file = ui.path("cached.scadence");
    let source = "// scadence-model:1\nconst body = box({ size:[4,4,4] });\n";
    let view = |name| {
        ui.run(
            name,
            &with(&open(&file), [tap(1.7, "render-log-toggle")]),
            2.8,
        )
    };
    fs::write(&file, source).unwrap();
    let first = view("cache-first-open");
    assert!(first.rendered() && first.has_text("SolidCraft only"));
    assert!(!first.has_text("SolidCraft only · cached"));
    let reopened = view("cache-unchanged-reopen");
    assert!(reopened.rendered() && reopened.has_text("SolidCraft only · cached"));
    fs::write(&file, source.replace("size:[4,4,4]", "size:[6,4,4]")).unwrap();
    let changed = view("cache-edited-reopen");
    assert!(changed.rendered() && changed.has_text("SolidCraft only"));
    assert!(!changed.has_text("SolidCraft only · cached"));
}

#[cfg(all(target_os = "macos", feature = "solidcraft"))]
#[test]
#[ignore = "strict backend test"]
fn solidcraft_strict_bracket_survives_sketch_edits_and_reopen() {
    let ui = Headless::new();
    let file = ui.path("strict-bracket.scadence");
    let original = include_str!("../../../../examples/constrained-bracket.scadence");
    let source = original.replace(
        "}, constraints: {",
        r#"    trimProbe: line({ from: [10,42], to: [28,42] }),
    trimFence: line({ from: [22,39], to: [22,45] }),
    growProbe: line({ from: [34,48], to: [44,48] }),
    growFence: line({ from: [48,45], to: [48,51] }),
    discard: line({ from: [10,50], to: [18,50] }),
}, constraints: {"#,
    );
    fs::write(&file, &source).unwrap();
    let capture = || Capture {
        size: Some([1440, 900]),
        solidcraft_strict: true,
        ..Capture::default()
    };
    let opened = open(&file);
    let assert_strict = |view: &Tree| {
        assert!(
            view.rendered() && view.has_text("SolidCraft experimental preview · SolidCraft only"),
            "{}: {:?}",
            view.name,
            view.elements
                .iter()
                .filter_map(|element| element["text"].as_str())
                .find(|text| text.contains("strict:"))
        );
    };
    let start = ui.capture(
        "strict-bracket-open",
        &with(&opened, [tap(1.7, "render-log-toggle")]),
        2.48,
        capture(),
    );
    assert_strict(&start);

    let editing = with(&opened, [tap(1.17, "model-item-sketch")]);
    let view = ui.capture("strict-bracket-sketch", &editing, 1.88, capture());
    assert!(view.find("constraint-fixed-point-bottom.from").is_some());
    let frame = Projection {
        pitch: -std::f64::consts::FRAC_PI_2,
        yaw: 0.,
        ..Projection::orbit(view.rect(), [30., 17.5, 2.5], 30_f64.hypot(17.5).hypot(2.5))
    };
    let point = |x, y| frame.screen([x, y, 0.]);
    let hover = |t, x, y| {
        let [x, y] = point(x, y);
        json!({"t":t,"type":"move","x":x,"y":y})
    };
    let refused = ui.capture(
        "strict-protect-constrained-edge",
        &with(
            &editing,
            [
                key(1.99, "t"),
                hover(2.23, 20., 0.),
                click(2.55, point(20., 0.)),
                menu(2.97, "file-save"),
            ],
        ),
        3.45,
        capture(),
    );
    assert!(refused.has_text("Remove constraint o before editing this line."));
    assert_eq!(fs::read_to_string(&file).unwrap(), source);

    let edited = ui.capture(
        "strict-bracket-cut-lines",
        &with(
            &editing,
            [
                key(1.99, "t"),
                hover(2.23, 26., 42.),
                click(2.55, point(26., 42.)),
                tap(2.98, "model-sketch-extend"),
                hover(3.21, 43., 48.),
                click(3.51, point(43., 48.)),
                key(3.93, "v"),
                click(4.15, point(14., 50.)),
                key(4.46, "Delete"),
                tap(4.96, "sketch-exit"),
                menu(5.78, "file-save"),
                tap(6.11, "render-log-toggle"),
            ],
        ),
        6.84,
        capture(),
    );
    assert_strict(&edited);
    let saved = fs::read_to_string(&file).unwrap();
    assert!(
        saved.contains("trimProbe: line({ from: [10,42], to: [22,42] })"),
        "{saved}"
    );
    assert!(
        saved.contains("growProbe: line({ from: [34,48], to: [48,48] })"),
        "{saved}"
    );
    assert!(!saved.contains("discard:"));
    let protected = original
        .split_once("}, constraints: {")
        .unwrap()
        .1
        .trim_end();
    assert!(
        saved.contains(protected),
        "the edit changed existing constraints or the saved extrusion reference"
    );

    let resized = ui.capture(
        "strict-bracket-reopen-and-resize",
        &with(
            &opened,
            [
                tap(1.29, "model-parameters-toggle"),
                tap(1.70, "model-parameter-width"),
                json!({"t":1.84,"type":"key","name":"a","cmd":true}),
                paste(2.01, "84"),
                key(2.32, "Enter"),
                menu(3.17, "file-save"),
                tap(3.46, "render-log-toggle"),
            ],
        ),
        4.32,
        capture(),
    );
    assert_strict(&resized);
    let resized_source = fs::read_to_string(&file).unwrap();
    assert!(resized_source.contains("width = parameter(84,"));
    assert!(resized_source.contains(protected));

    let with_region = resized_source.replacen(
        "drawings: {",
        "drawings: {\n    spare: rectangle({ at: [100, 55], size: [10, 8] }),",
        1,
    );
    assert_ne!(with_region, resized_source);
    scadence_openscad::model::read(&with_region).unwrap();
    ui.capture(
        "strict-bracket-add-closed-region",
        &with(
            &opened,
            [
                tap(1.7, "model-code"),
                tap(2.2, "source-editor"),
                json!({"t":2.35,"type":"key","name":"a","cmd":true}),
                paste(2.55, &with_region),
                menu(3.20, "file-save"),
            ],
        ),
        3.85,
        capture(),
    );
    let with_region_saved = fs::read_to_string(&file).unwrap();
    assert_eq!(with_region_saved.trim(), with_region.trim());
    let region_reopened = ui.capture(
        "strict-bracket-reopen-closed-region",
        &with(&opened, [tap(1.70, "render-log-toggle")]),
        2.55,
        capture(),
    );
    assert_strict(&region_reopened);

    let broken = ui.path("broken-reference.scadence");
    let bad_source =
        resized_source.replacen("refs:[\"bottom.from\"]", "refs:[\"obsolete.from\"]", 1);
    assert_ne!(bad_source, resized_source);
    fs::write(&broken, bad_source).unwrap();
    let invalid = ui.capture(
        "strict-broken-reference",
        &with(&open(&broken), [tap(1.7, "render-log-toggle")]),
        2.48,
        capture(),
    );
    assert!(invalid.has_text("SolidCraft strict:") && invalid.has_text("obsolete.from"));
    assert!(!invalid.rendered());

    let mixed = ui.path("mixed.scadence");
    let mixed_source = "// scadence-model:1\nconst imported = importedMesh({ vertices: [[0,0,0],[1,0,0],[0,1,0],[0,0,1]], faces: [[0,2,1],[0,1,3],[0,3,2],[1,2,3]] });\nconst block = box({ at:[4,0,0], size:[2,2,2] });\n";
    fs::write(&mixed, mixed_source).unwrap();
    let mixed_view = ui.capture(
        "strict-mixed-mesh-and-solid",
        &with(&open(&mixed), [tap(1.7, "render-log-toggle")]),
        2.48,
        capture(),
    );
    assert_strict(&mixed_view);

    let unsupported = ui.path("unsupported.scadence");
    fs::write(
        &unsupported,
        format!("{mixed_source}const cut = subtract(block, imported);\n"),
    )
    .unwrap();
    let rejected = ui.capture(
        "strict-no-fallback",
        &with(&open(&unsupported), [tap(1.7, "render-log-toggle")]),
        2.48,
        capture(),
    );
    assert!(rejected.has_text("SolidCraft strict:") && rejected.has_text("embedded mesh imported"));
    assert!(!rejected.rendered());

    let export = |from: &Path, to: &Path| {
        Command::new(env!("CARGO_BIN_EXE_scadence"))
            .env("SCADENCE_SOLIDCRAFT_STRICT", "1")
            .arg("export")
            .arg(from)
            .arg("--output")
            .arg(to)
            .output()
            .unwrap()
    };
    let missing = ui.path("unsupported.scad");
    let refused = export(&unsupported, &missing);
    assert!(!refused.status.success() && !missing.exists());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("SolidCraft strict:"));

    let scad = ui.path("bracket.scad");
    let exported = export(&file, &scad);
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    let mesh = scadence_openscad::render_file(&scad).unwrap().mesh;
    let width = mesh
        .positions
        .iter()
        .map(|p| p[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (width - 84.).abs() < 0.001,
        "the edited width must reach the strict export"
    );
    let compatibility = ui.capture("strict-keeps-scad", &open(&scad), 2.26, capture());
    assert!(compatibility.rendered());

    let imported = ui.path("imported.scadence");
    let converted = export(&scad, &imported);
    assert!(
        converted.status.success(),
        "{}",
        String::from_utf8_lossy(&converted.stderr)
    );
    let reimport = ui.capture(
        "strict-reopens-embedded-mesh",
        &with(&open(&imported), [tap(1.7, "render-log-toggle")]),
        2.48,
        capture(),
    );
    assert!(reimport.has_text("Embedded mesh · no geometry evaluator") && reimport.rendered());
}

fn backend() -> (Option<PathBuf>, bool) {
    let cli = std::env::var_os("SCADENCE_TEST_SOLIDCRAFT").map(PathBuf::from);
    let native = cfg!(feature = "solidcraft") && cli.is_none();
    assert!(
        native || cli.is_some(),
        "enable SolidCraft or set the CLI path"
    );
    (cli, native)
}

fn capture(cli: Option<&Path>, native: bool) -> Capture<'_> {
    Capture {
        size: Some([1440, 900]),
        solidcraft: cli,
        solidcraft_native: native,
        ..Capture::default()
    }
}

#[test]
#[ignore = "requires macOS and a SolidCraft CLI or native build"]
fn solidcraft_preview_keeps_code_and_face_edits_in_one_document() {
    let (cli, native) = backend();
    let ui = Headless::new();
    let model = ui.path("plate.scadence");
    let source = include_str!("../../../../examples/plate-and-fixture.scadence");
    let edited = source.replace("thickness = 10", "thickness = 17");
    fs::write(&model, source).unwrap();
    let capture = || capture(cli.as_deref(), native);
    let opened = open(&model);
    let assert_candidate = |view: &Tree| {
        assert!(view.rendered());
        assert!(view.find("render-log-content").is_some());
        assert!(
            view.has_text("SolidCraft experimental preview"),
            "{}: {:?}",
            view.name,
            view.elements
                .iter()
                .filter_map(|element| element["text"].as_str())
                .find(|text| text.contains("OpenRSCAD"))
        );
    };

    let before_edit = if native {
        let fit = with(&opened, [menu(1.43, "view-fit")]);
        let view = ui.capture("solidcraft-before-code", &fit, 1.94, capture());
        let radius = 41_f64.hypot(15.).hypot(8.);
        let point = Projection::orbit(view.rect(), [41., 15., 8.], radius).screen([30., 15., 10.]);
        with(&fit, [click(2.05, point)])
    } else {
        opened.clone()
    };
    let code = ui.capture(
        "solidcraft-edit-code",
        &with(
            &before_edit,
            [
                tap(2.42, "model-code"),
                tap(2.95, "source-editor"),
                json!({"t":3.08,"type":"key","name":"a","cmd":true}),
                paste(3.24, &edited),
                menu(4., "file-save"),
                tap(4.29, "model-code"),
                tap(4.65, "render-log-toggle"),
            ],
        ),
        5.26,
        capture(),
    );
    assert_candidate(&code);
    if native {
        assert!(
            code.has_text("SolidCraft only"),
            "the plate should bypass legacy solid evaluation"
        );
        assert!(
            code.find("model-extrude-arrow").is_some(),
            "the selected face must survive the parameter rebuild without a second click"
        );
    }
    assert_eq!(fs::read_to_string(&model).unwrap().trim(), edited.trim());

    let fit = with(&opened, [menu(1.43, "view-fit")]);
    let view = ui.capture("solidcraft-fit", &fit, 1.94, capture());
    let radius = 41_f64.hypot(15.).hypot(8.5);
    let point = Projection::orbit(view.rect(), [41., 15., 8.5], radius).screen([30., 15., 17.]);
    let armed = with(&fit, [click(1.98, point), tap(2.27, "model-extrude")]);
    let arrow_key = "model-extrude-arrow";
    let initial = ui.capture("solidcraft-armed", &armed, 3.05, capture());
    assert!(initial.has_text("SolidCraft experimental draft"));
    let rect = &initial.item(arrow_key)["rect"];
    let pixel = |i: usize| rect[i].as_f64().unwrap();
    let dragged = with(
        &armed,
        [
            json!({"t":3.23,"type":"drag","x":pixel(0) + pixel(2) / 2.,"y":pixel(1) + pixel(3) / 2.,"dx":0,"dy":-42,"dur":0.4}),
        ],
    );
    let live = ui.capture("solidcraft-live-draft", &dragged, 4.64, capture());
    assert!(live.has_text("SolidCraft experimental draft"));
    if native {
        assert!(
            live.has_text("warm session · SolidCraft only"),
            "the in-process drag should edit the existing session without legacy solid evaluation"
        );
    }
    assert_ne!(
        &live.item(arrow_key)["rect"],
        rect,
        "the drag must change the draft"
    );
    assert_eq!(fs::read_to_string(&model).unwrap().trim(), edited.trim());

    let exact = with(
        &dragged,
        [
            focus(4.68, "model-extrude-distance"),
            json!({"t":4.81,"type":"key","name":"a","cmd":true}),
            paste(4.98, "4"),
            key(5.42, "Enter"),
            key(6.32, "Enter"),
        ],
    );
    let save_with_log = |steps: &[Value], t: f64| {
        with(
            steps,
            [menu(t, "file-save"), tap(t + 0.30, "render-log-toggle")],
        )
    };
    let extrusion = ui.capture(
        "solidcraft-extrude-face",
        &save_with_log(&exact, 7.),
        7.90,
        capture(),
    );
    assert_candidate(&extrusion);
    let saved = fs::read_to_string(&model).unwrap();
    assert!(
        saved.contains("extrude(body_1.face(\"top\"), { distance: 4"),
        "{saved}"
    );

    fs::write(&model, &edited).unwrap();
    let undo = with(
        &exact,
        [json!({"t":6.91,"type":"key","name":"z","cmd":true})],
    );
    let undone = ui.capture(
        "solidcraft-undo",
        &save_with_log(&undo, 7.61),
        8.58,
        capture(),
    );
    assert_candidate(&undone);
    assert_eq!(fs::read_to_string(&model).unwrap().trim(), edited.trim());

    let redo = with(
        &undo,
        [json!({"t":7.61,"type":"key","name":"z","cmd":true,"shift":true})],
    );
    let redone = ui.capture(
        "solidcraft-redo",
        &save_with_log(&redo, 8.31),
        9.16,
        capture(),
    );
    assert_candidate(&redone);
    assert_eq!(fs::read_to_string(&model).unwrap(), saved);

    let final_radius = 41_f64.hypot(15.).hypot(10.5);
    let top =
        Projection::orbit(view.rect(), [41., 15., 10.5], final_radius).screen([30., 15., 21.]);
    let reopen = ui.capture(
        "solidcraft-reopen",
        &with(
            &fit,
            [
                click(1.98, top),
                tap(2.27, "model-extrude"),
                tap(3.31, "render-log-toggle"),
            ],
        ),
        3.98,
        capture(),
    );
    assert_candidate(&reopen);
    assert!(
        reopen.has_text("SolidCraft experimental draft"),
        "the rebuilt top face must still be extrudable"
    );
    let output = ui.path("plate.scad");
    let export = Command::new(env!("CARGO_BIN_EXE_scadence"))
        .arg("export")
        .arg(&model)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        export.status.success(),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let scad = scadence_openscad::render_file(&output).unwrap();
    let height = scad
        .mesh
        .positions
        .iter()
        .map(|p| p[2])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!((height - 21.).abs() < 0.001, "exported height {height}");

    let bracket = ui.path("bracket.scadence");
    let source = include_str!("../../../../examples/constrained-bracket.scadence");
    fs::write(&bracket, source).unwrap();
    let bracket_view = ui.capture(
        "solidcraft-bracket",
        &with(&open(&bracket), [tap(1.63, "render-log-toggle")]),
        2.45,
        capture(),
    );
    assert_candidate(&bracket_view);
    assert_eq!(fs::read_to_string(&bracket).unwrap(), source);
}

#[test]
#[ignore = "requires macOS and a SolidCraft CLI or native build"]
fn solidcraft_preview_keeps_an_attached_sketch_after_moving_a_box_face() {
    let (cli, native) = backend();
    let capture = || capture(cli.as_deref(), native);
    let ui = Headless::new();
    let model = ui.path("attached.scadence");
    let source = r#"// scadence-model:1
const blank = box({ size: [20,30,10] });
const layout = sketch({ plane: blank.face("top"), drawings: [rectangle({ at: [1,1], size: [3,2] })] });
"#;
    fs::write(&model, source).unwrap();
    let fit = with(&open(&model), [menu(1.45, "view-fit")]);
    let view = ui.capture("move-fit", &fit, 1.99, capture());
    let radius = 10_f64.hypot(15.).hypot(5.);
    let point = Projection::orbit(view.rect(), [10., 15., 5.], radius).screen([14., 17., 10.]);
    let armed = with(
        &fit,
        [
            tap(1.75, "model-item-eye-sketch"),
            click(2.08, point),
            tap(2.38, "model-move-face"),
        ],
    );
    let initial = ui.capture("move-armed", &armed, 3.19, capture());
    assert!(initial.has_text("SolidCraft experimental draft"));
    let arrow_key = "model-extrude-arrow";
    let rect = &initial.item(arrow_key)["rect"];
    let pixel = |i: usize| rect[i].as_f64().unwrap();
    let dragged = with(
        &armed,
        [
            json!({"t":3.35,"type":"drag","x":pixel(0) + pixel(2) / 2.,"y":pixel(1) + pixel(3) / 2.,"dx":0,"dy":-30,"dur":0.4}),
        ],
    );
    let preview = ui.capture("move-draft", &dragged, 4.68, capture());
    assert!(preview.has_text("SolidCraft experimental draft"));
    assert_ne!(&preview.item(arrow_key)["rect"], rect);
    assert_eq!(fs::read_to_string(&model).unwrap(), source);

    let moved = ui.capture(
        "move-commit",
        &with(
            &dragged,
            [
                focus(4.72, "model-extrude-distance"),
                json!({"t":4.86,"type":"key","name":"a","cmd":true}),
                paste(5.01, "4"),
                key(5.41, "Enter"),
                key(6.32, "Enter"),
                menu(7.10, "file-save"),
            ],
        ),
        7.79,
        capture(),
    );
    assert!(moved.rendered());
    let saved = fs::read_to_string(&model).unwrap();
    assert!(
        saved.contains("moveFace(blank, { faces: [\"top\"], distance: 4"),
        "{saved}"
    );
    let result = scadence_openscad::render_model(&saved, Some(&model))
        .result
        .unwrap();
    let [sketch] = result.outline.as_slice() else {
        panic!("expected one attached sketch")
    };
    assert!(
        (sketch.plane.origin[2] - 14.).abs() < 0.001,
        "the attached sketch must follow the moved top face"
    );
    let reopened = ui.capture(
        "move-reopen",
        &with(&open(&model), [tap(1.70, "render-log-toggle")]),
        2.58,
        capture(),
    );
    assert!(reopened.has_text("SolidCraft experimental preview"));
}
