use super::*;

const BOXES: &str = "// scadence-model:1\n\
const body_1 = box({ at:[0,0,0], size:[20,20,10] });\n\
const body_2 = box({ at:[5,5,-1], size:[6,6,19] });\n\
const body_3 = box({ at:[8,8,2], size:[6,5,14] });\n";

const ANGLES: &str = r#"// scadence-model:1
const sketch_1 = sketch({ drawings: {
    line_1: line({ from:[0,-10], to:[20,-10] }),
    line_2: line({ from:[20,-10], to:[30,10] }),
    line_3: line({ from:[30,10], to:[-10,20] }),
    line_4: line({ from:[-10,20], to:[-30,0] }),
    line_5: line({ from:[-30,0], to:[0,-10] }),
    line_6: line({ from:[0,-10], to:[0,0] }),
    line_7: line({ from:[0,0], to:[10,-10] })
} });
const body_1 = extrude(sketch_1.face({ paths: [[
    ["line_1.line","line_1.line@0","line_1.line@1"],
    ["line_2.line","line_1.line@1","line_2.line@1"],
    ["line_3.line","line_2.line@1","line_3.line@1"],
    ["line_4.line","line_3.line@1","line_4.line@1"],
    ["line_5.line","line_4.line@1","line_1.line@0"]
]] }), { distance: 16 });
const body_2 = extrude(sketch_1.face({ paths: [[
    ["line_1.line","line_1.line@0","line_7.line@1"],
    ["line_7.line","line_7.line@1","line_6.line@1"],
    ["line_6.line","line_6.line@1","line_1.line@0"]
]] }), { distance: 24 });
"#;

fn assert_role(view: &Tree, op: &str, body: &str, target: bool) {
    let label = if target {
        "Switch target to cutter"
    } else {
        "Switch cutter to target"
    };
    assert_eq!(
        view.item(&format!("model-{op}-marker-{body}"))["label"],
        label
    );
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn boolean_roles_and_multi_target_preview() {
    boolean_workflow(BOXES, false, false);
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn boolean_roles_on_angled_prisms() {
    boolean_workflow(ANGLES, true, false);
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn shallow_sketch_walls_and_shared_edge_are_pickable() {
    let ui = Headless::new();
    let model = ui.path("angles.scadence");
    let (prism, _) = ANGLES.split_once("const body_2 = extrude").unwrap();
    fs::write(&model, prism).unwrap();
    let opened = open(&model);
    let view = ui.run("angled-prism", &opened, 1.15);
    let frame = Projection::orbit(view.rect(), [0., 5., 8.], 30_f64.hypot(15.).hypot(8.));
    for (name, point, expected) in [
        ("first-wall", [10., -10., 8.], "1 face"),
        ("diagonal-wall", [-15., -5., 8.], "1 face"),
        ("shared-edge", [0., -10., 8.], "1 edge"),
    ] {
        let picked = ui.run(
            name,
            &with(&opened, [click(1.05, frame.screen(point))]),
            1.55,
        );
        assert_eq!(
            picked.item("model-solid-selection")["text"],
            expected,
            "{name}"
        );
    }
}

#[cfg(all(target_os = "macos", feature = "solidcraft"))]
#[test]
#[ignore = "strict backend test"]
fn solidcraft_strict_boolean_boxes() {
    boolean_workflow(BOXES, false, true);
}

#[cfg(all(target_os = "macos", feature = "solidcraft"))]
#[test]
#[ignore = "strict backend test"]
fn solidcraft_strict_boolean_angled_prisms() {
    boolean_workflow(ANGLES, true, true);
}

fn boolean_workflow(source: &str, angled: bool, strict: bool) {
    let ui = Headless::new();
    let run = |name: &str, events: &[Value], seconds: f64| {
        if !strict {
            return ui.run(name, events, seconds);
        }
        let stretch = 1.35;
        let events: Vec<_> = events
            .iter()
            .cloned()
            .map(|mut event| {
                event["t"] = json!(event["t"].as_f64().unwrap() * stretch);
                event
            })
            .collect();
        ui.capture(
            name,
            &events,
            seconds * stretch,
            Capture {
                solidcraft_strict: true,
                ..Capture::default()
            },
        )
    };
    let model = ui.path("subtract.scadence");
    fs::write(&model, source).unwrap();
    let opened = open(&model);
    let start = with(&opened, [tap(0.93, "model-item-body")]);
    let one = run("one-body", &start, 1.30);
    assert_eq!(one.item("model-solid-selection")["text"], "1 body");
    one.item("model-subtract");

    let both = with(
        &opened,
        [
            tap(0.93, "model-item-body_2"),
            json!({"t":1.16,"hold":"shift"}),
            tap(1.34, "model-item-body"),
            json!({"t":1.48,"hold":""}),
        ],
    );
    let picked = run("two-bodies", &both, 1.75);
    assert_eq!(picked.item("model-solid-selection")["text"], "2 bodies");
    picked.item("model-subtract");
    for op in ["subtract", "intersect"] {
        let roles = run(
            &format!("{op}-default-roles"),
            &with(&both, [tap(1.72, &format!("model-{op}"))]),
            2.75,
        );
        assert_role(&roles, op, "body_1", true);
        assert_role(&roles, op, "body_2", false);
        roles.item(&format!("model-{op}-preview"));
    }

    let rect = picked.rect();
    let frame = if angled {
        Projection::orbit(rect, [0., 5., 12.], 30_f64.hypot(15.).hypot(12.))
    } else {
        Projection::orbit(rect, [10., 10., 8.5], 10_f64.hypot(10.).hypot(9.5))
    };
    let (target, cutter) = if angled {
        ([15., 5., 16.], [3., -7., 24.])
    } else {
        ([15., 4., 10.], [8., 8., 18.])
    };
    let preview = with(
        &start,
        [
            tap(1.33, "model-subtract"),
            tap(1.72, "model-subtract-change-target"),
            click(2.07, frame.screen(target)),
            click(2.38, frame.screen(cutter)),
        ],
    );
    let staged = run("preview-subtract", &preview, 3.30);
    staged.item("model-subtract-preview");
    assert_role(&staged, "subtract", "body_1", true);
    assert_role(&staged, "subtract", "body_2", false);
    assert_eq!(fs::read_to_string(&model).unwrap(), source);

    if !angled {
        let promote = with(
            &both,
            [
                tap(1.72, "model-subtract"),
                tap(2.28, "model-subtract-marker-body_2"),
            ],
        );
        let promoted = run("promote-cutter", &promote, 3.12);
        assert_role(&promoted, "subtract", "body_1", true);
        assert_role(&promoted, "subtract", "body_2", true);
        assert!(promoted.find("model-subtract-preview").is_none());
        let add = with(&promote, [click(3.18, frame.screen([13., 12., 16.]))]);
        let batch = run("add-cutter-to-multiple-targets", &add, 4.05);
        assert_role(&batch, "subtract", "body_3", false);
        batch.item("model-subtract-preview");
        let demoted = run(
            "demote-target",
            &with(
                &add,
                [
                    tap(4.09, "model-subtract-marker-body_1"),
                    tap(4.50, "model-subtract-remove-body_3"),
                ],
            ),
            5.32,
        );
        assert_role(&demoted, "subtract", "body_1", false);
        assert_role(&demoted, "subtract", "body_2", true);
        assert!(demoted.find("model-subtract-marker-body_3").is_none());
        run(
            "apply-multiple-targets",
            &with(
                &add,
                [tap(4.09, "model-subtract-apply"), menu(4.70, "file-save")],
            ),
            5.30,
        );
        let saved = fs::read_to_string(&model).unwrap();
        assert!(
            saved.contains("subtract(body_1, body_3)")
                && saved.contains("subtract(body_2, body_3)")
        );
        fs::write(&model, source).unwrap();

        let swap = with(
            &both,
            [
                tap(1.72, "model-intersect"),
                tap(2.12, "model-intersect-change-target"),
                tap(2.44, "model-intersect-target-body_2"),
            ],
        );
        let switched = run("swap-intersect-roles", &swap, 3.20);
        assert_role(&switched, "intersect", "body_2", true);
        assert_role(&switched, "intersect", "body_1", false);
        run(
            "apply-intersect",
            &with(
                &swap,
                [tap(3.22, "model-intersect-apply"), menu(3.90, "file-save")],
            ),
            4.45,
        );
        assert!(
            fs::read_to_string(&model)
                .unwrap()
                .contains("intersect(body_2, body_1)")
        );
        fs::write(&model, source).unwrap();
    }

    let cancelled = run(
        "cancel-preview",
        &with(&preview, [key(3.35, "Escape"), menu(3.73, "file-save")]),
        4.17,
    );
    assert!(cancelled.find("model-subtract-preview").is_none());
    assert_eq!(fs::read_to_string(&model).unwrap(), source);
    let done = run(
        "commit-subtract",
        &with(
            &preview,
            [tap(3.43, "model-subtract-apply"), menu(4.10, "file-save")],
        ),
        4.65,
    );
    assert!(
        fs::read_to_string(&model)
            .unwrap()
            .contains("subtract(body_1, body_2)")
    );
    assert!(done.rendered());
    if !angled {
        fs::write(&model, source).unwrap();
        let kept = run(
            "keep-removed",
            &with(
                &preview,
                [
                    tap(3.35, "model-subtract-keep"),
                    tap(if strict { 5.35 } else { 4.20 }, "model-subtract-apply"),
                    menu(if strict { 6.05 } else { 4.80 }, "file-save"),
                ],
            ),
            if strict { 6.70 } else { 5.35 },
        );
        assert!(
            fs::read_to_string(model)
                .unwrap()
                .contains("subtract(body_1, body_2, { keepRemoved: true })")
        );
        kept.item("model-item-removed_1");
    }
}
