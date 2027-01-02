use std::f64::consts::FRAC_PI_2;

use super::*;

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn pegboard_from_blank_document() {
    let ui = Headless::new();
    let recording = std::env::var_os("SCADENCE_PEGBOARD_OUTPUT").map(|path| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path);
        fs::create_dir(&path).expect("SCADENCE_PEGBOARD_OUTPUT must be a new directory");
        path
    });
    let out = recording.clone().unwrap_or_else(|| ui.path("output"));
    let project = out.join("project");
    fs::create_dir_all(&project).unwrap();
    let model = project.join("pegboard.scadence");
    let movie = recording.as_ref().map(|dir| dir.join("pegboard.mp4"));
    let snap = out.join("pegboard.png");
    let start = vec![
        menu(0.15, "file-new"),
        tap(0.62, "model-sketch"),
        key(0.98, "Enter"),
    ];
    let aligned = ui.capture(
        "align",
        &start,
        1.35,
        Capture {
            perspective: true,
            ..Capture::default()
        },
    );
    let radius = 100_f64.hypot(100.).hypot(2.);
    let rect = aligned.rect();
    let orthographic = Projection {
        pitch: -FRAC_PI_2,
        yaw: 0.,
        ..Projection::orbit(rect, [0., 0., 2.], radius)
    };
    let solid = Projection {
        fov: 50.,
        ..Projection::orbit(rect, [0.; 3], radius)
    };
    let zoom_scroll: f64 = -210.;
    let unfitted = Projection {
        radius: 50.,
        zoom: (zoom_scroll * 0.005).exp(),
        ..solid
    };
    let [cx, cy] = orthographic.screen([0.; 3]);
    let perspective = |t| json!({"t":t,"type":"double-click","key":"view-cube"});
    let slot = |t: f64, x, y| {
        [
            tap(t, "model-slot"),
            click(t + 0.22, orthographic.screen([x, y, 0.])),
            click(t + 0.46, orthographic.screen([x, y + 10., 0.])),
            focus(t + 0.68, "sketch-width"),
            paste(t + 0.79, "5"),
            focus(t + 0.91, "sketch-height"),
            paste(t + 1.02, "15"),
            key(t + 1.16, "Enter"),
            tap(t + 1.54, "sketch-exit"),
            perspective(t + 1.68),
            click(t + 1.92, solid.screen([x, y, 0.])),
            tap(t + 2.16, "model-extrude"),
            key(t + 2.54, "Enter"),
        ]
    };

    // Fit needs a body; zoom out before drawing the initial plate.
    let mut steps = with(
        &start,
        [
            json!({"t":1.13,"type":"wheel","x":cx,"y":cy,"dy":zoom_scroll}),
            key(1.25, "r"),
            click(1.50, [cx, cy]),
            key(1.76, "Tab"),
            paste(1.91, "200"),
            key(2.07, "Tab"),
            paste(2.22, "200"),
            key(2.40, "Enter"),
            tap(2.72, "sketch-exit"),
            perspective(2.88),
            click(3.10, unfitted.screen([20., 0., 0.])),
            tap(3.34, "model-extrude"),
        ],
    );
    steps.extend(field(3.59, "input", "4"));
    steps.extend([
        menu(4.34, "view-fit"),
        tap(4.60, "model-item-eye-body"),
        tap(4.83, "model-item-eye-sketch"),
        tap(5.10, "model-sketch"),
        tap(5.36, "sketch-plane-xy"),
    ]);
    steps.extend(slot(5.60, -90., -90.));
    pattern(&mut steps, 8.68, "body_2");
    steps.extend([
        tap(11.92, "model-item-eye-pattern_3"),
        tap(12.23, "model-sketch"),
        tap(12.49, "sketch-plane-xy"),
    ]);
    steps.extend(slot(12.73, -70., -70.));
    pattern(&mut steps, 15.80, "body_3");
    steps.extend([
        tap(18.86, "model-item-eye-body"),
        tap(19.43, "model-item-body"),
        tap(19.66, "model-subtract"),
        tap(19.90, "model-subtract-cutter-pattern_4"),
        tap(20.37, "model-subtract-cutter-pattern_3"),
        tap(21.80, "model-subtract-apply"),
        tap(22.53, "model-item-eye-pattern_4"),
        tap(22.79, "model-item-eye-sketch_2"),
        tap(23.05, "model-item-eye-sketch_3"),
        menu(23.42, "file-save"),
        dialog(23.66, &model),
        click(24.04, [cx + 235., cy + 225.]),
        json!({"t":24.31,"type":"drag","x":cx+110.,"y":cy+120.,"dx":24,"dy":-20,"dur":0.32}),
        json!({"t":24.74,"type":"move","x":100,"y":710}),
    ]);
    // Wait for draft and committed renders before scripting the next modeling gesture.
    let pace = if cfg!(feature = "solidcraft") { 2. } else { 1. };
    for event in &mut steps {
        if event["t"].as_f64().is_some_and(|t| t > 1.) {
            event["t"] = json!(event["t"].as_f64().unwrap() * pace);
        }
    }
    let view = ui.capture(
        "pegboard",
        &steps,
        27.1 * pace,
        Capture {
            perspective: true,
            snap: Some(&snap),
            movie: movie.as_deref(),
            ..Capture::default()
        },
    );
    assert!(view.find("source-editor").is_none());
    view.item("model-item-body");
    let code = fs::read_to_string(&model).unwrap();
    for expected in [
        "size: [200, 200]",
        "distance: 4",
        "extrude(sketch_2.face(",
        "extrude(sketch_3.face(",
        "subtract(body_1, pattern_4)",
        "subtract(result_1, pattern_3)",
        "pattern_3: { visible: false }",
        "pattern_4: { visible: false }",
    ] {
        assert!(code.contains(expected), "missing {expected} in {code}");
    }
    assert_eq!(code.matches("width: 5, length: 15, angle: 90").count(), 2);
    assert_eq!(code.matches("count: 5, spacing: 40").count(), 4);
    assert_eq!(code.matches(" = pattern(").count(), 2);
    assert!(view.rendered());
    if let Some(movie) = movie {
        assert!(movie.is_file());
        println!("Pegboard recording: {}", movie.display());
    }
}

fn pattern(steps: &mut Events, t: f64, seed: &str) {
    steps.extend([
        tap(t, &format!("model-item-{seed}")),
        tap(t + 0.25, "model-linear-pattern"),
    ]);
    for (offset, name, value) in [
        (0.52, "model-pattern-count-0", "5"),
        (1.02, "model-pattern-spacing-0", "40"),
        (1.52, "model-pattern-count-1", "5"),
        (2.02, "model-pattern-spacing-1", "40"),
    ] {
        steps.extend(field(t + offset, name, value).into_iter().take(3));
    }
    steps.extend([
        focus(t + 2.44, "model-pattern-spacing-2"),
        key(t + 2.53, "Tab"),
    ]);
}
