//! Compatibility probes only. The released application does not depend on SolidCraft.
use std::{ffi::OsStr, fs, path::Path, process::Command};

use scadence_viewport::Mesh;
use serde_json::{Value, json};

#[path = "../src/solidcraft/translate.rs"]
mod translate;

const BRACKET: &str = include_str!("../../../examples/constrained-bracket.scadence");

fn bounds_and_volume(mesh: &Mesh) -> ([f64; 3], [f64; 3], f64) {
    assert!(!mesh.indices.is_empty());
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in &mesh.positions {
        for (i, v) in p.map(f64::from).into_iter().enumerate() {
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
    }
    let volume = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&face| {
            let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] =
                face.map(|i| mesh.positions[i as usize].map(f64::from));
            ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx)
        })
        .sum::<f64>()
        .abs()
        / 6.;
    (lo, hi, volume)
}

fn near(value: f64, expected: f64, tolerance: f64) {
    assert!(
        (value - expected).abs() <= tolerance,
        "{value} vs {expected} (tolerance {tolerance})"
    );
}

fn run(program: &OsStr, args: &[&OsStr]) -> Vec<u8> {
    let result = Command::new(program).args(args).output().unwrap();
    assert!(
        result.status.success(),
        "{program:?} {args:?}: {}\n{}",
        String::from_utf8_lossy(&result.stderr),
        String::from_utf8_lossy(&result.stdout)
    );
    result.stdout
}

#[test]
fn edited_scadence_models_reopen_and_export_to_standalone_openscad() {
    let temp = tempfile::tempdir().unwrap();
    for (name, source) in [
        (
            "constrained bracket",
            BRACKET.replace("parameter(60,", "parameter(80,"),
        ),
        (
            "subtract pocket",
            include_str!("../../../examples/subtract-pocket.scadence").into(),
        ),
        (
            "intersect",
            include_str!("../../../examples/intersect-overlap.scadence").into(),
        ),
        (
            "fillet",
            include_str!("../../../examples/fillet-box.scadence").into(),
        ),
        (
            "chamfer",
            include_str!("../../../examples/chamfer-box.scadence").into(),
        ),
        (
            "split",
            include_str!("../../../examples/split-plate.scadence").into(),
        ),
        (
            "move-face",
            include_str!("../../../examples/move-face-block.scadence").into(),
        ),
    ] {
        let input = temp.path().join(format!("{name}.scadence"));
        let output = input.with_extension("scad");
        fs::write(&input, source).unwrap();
        let source = fs::read_to_string(&input).unwrap();
        let native = scadence_openscad::render_model(&source, Some(&input))
            .result
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let model = scadence_openscad::model::read(&source).unwrap();
        let (lo, hi, volume) = model
            .bodies()
            .filter(|f| !f.body.hidden)
            .map(|f| {
                bounds_and_volume(
                    &native
                        .bodies
                        .iter()
                        .find(|(id, _)| id == &f.body.id)
                        .unwrap()
                        .1,
                )
            })
            .reduce(|(lo, hi, volume), (next_lo, next_hi, next_volume)| {
                (
                    std::array::from_fn(|i| lo[i].min(next_lo[i])),
                    std::array::from_fn(|i| hi[i].max(next_hi[i])),
                    volume + next_volume,
                )
            })
            .unwrap();
        if name == "constrained bracket" {
            near(hi[0], 80., 0.001);
        }
        run(
            OsStr::new(env!("CARGO_BIN_EXE_scadence")),
            &[
                OsStr::new("export"),
                input.as_os_str(),
                OsStr::new("--output"),
                output.as_os_str(),
            ],
        );
        let exported = fs::read_to_string(&output).unwrap();
        assert!(
            !exported.contains("import(") && !exported.contains("include"),
            "{name}"
        );
        let reopened =
            scadence_openscad::render_file(&output).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (scad_lo, scad_hi, scad_volume) = bounds_and_volume(&reopened.mesh);
        for (actual, expected) in scad_lo
            .into_iter()
            .chain(scad_hi)
            .zip(lo.into_iter().chain(hi))
        {
            near(actual, expected, 0.002);
        }
        // Curves use different tessellation in the native kernel; the reimport below
        // still checks the exact exported mesh with the tighter, same-mesh tolerance.
        let relative = match name {
            "constrained bracket" | "fillet" | "move-face" => 0.005,
            _ => 0.0001,
        };
        assert!(
            (scad_volume - volume).abs() <= volume * relative,
            "{name}: {scad_volume} vs {volume}"
        );

        let imported = temp.path().join(format!("reimported {name}.scadence"));
        run(
            OsStr::new(env!("CARGO_BIN_EXE_scadence")),
            &[
                OsStr::new("export"),
                output.as_os_str(),
                OsStr::new("--output"),
                imported.as_os_str(),
            ],
        );
        let imported_model = scadence_openscad::render_model(
            &fs::read_to_string(&imported).unwrap(),
            Some(&imported),
        )
        .result
        .unwrap();
        let (imported_lo, imported_hi, imported_volume) = bounds_and_volume(&imported_model.mesh);
        assert_eq!((imported_lo, imported_hi), (scad_lo, scad_hi), "{name}");
        near(imported_volume, scad_volume, scad_volume * 0.0001);
    }
}

#[test]
fn translator_rejects_features_it_cannot_preserve() {
    assert!(
        translate::commands("// scadence-model:1\nconst width = 3 / 0;\nconst seed = box({ size: [width,10,10] });\n", &[])
            .unwrap_err()
            .contains("unsupported scalar expression")
    );
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_replays_a_native_plate_model_with_a_live_parameter() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    let commands = temp.path().join("plate.json");
    let design = temp.path().join("plate.sc");
    let source = include_str!("../../../examples/plate-and-fixture.scadence").replace(
        "view({",
        "const pin = cylinder({ at: [100, 0, 0], radius: 5, height: thickness });\nview({",
    );
    fs::write(
        &commands,
        serde_json::to_vec(&translate::commands(&source, &[]).unwrap()).unwrap(),
    )
    .unwrap();
    script(&cli, &commands, &design);
    for (thickness, parameter) in [(10., "thickness=10"), (17., "thickness=17")] {
        let source = source.replace("thickness = 10", &format!("thickness = {thickness}"));
        let native = scadence_openscad::render_model(&source, None)
            .result
            .unwrap();
        let report = eval(&cli, &design, parameter);
        assert_eq!(report["body_count"], 3);
        for (binding, mesh) in &native.bodies {
            let solid = report["bodies"]
                .as_array()
                .unwrap()
                .iter()
                .find(|body| body["name"] == *binding)
                .unwrap();
            let (lo, hi, volume) = bounds_and_volume(mesh);
            for i in 0..3 {
                near(solid["bbox"]["min"][i].as_f64().unwrap(), lo[i], 0.001);
                near(solid["bbox"]["max"][i].as_f64().unwrap(), hi[i], 0.001);
            }
            // Native cylinders currently use a 32-sided mesh, not an exact circle.
            let tolerance = if binding == "pin" {
                volume * 0.007
            } else {
                0.001
            };
            near(solid["volume_mm3"].as_f64().unwrap(), volume, tolerance);
        }
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_replays_named_box_edge_finishes() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    for (name, source, parameter) in [
        (
            "fillet",
            include_str!("../../../examples/fillet-box.scadence"),
            "radius=2",
        ),
        (
            "chamfer",
            include_str!("../../../examples/chamfer-box.scadence"),
            "setback=2",
        ),
    ] {
        let commands = temp.path().join(format!("{name}.json"));
        let design = temp.path().join(format!("{name}.sc"));
        fs::write(
            &commands,
            serde_json::to_vec(&translate::commands(source, &[]).unwrap()).unwrap(),
        )
        .unwrap();
        script(&cli, &commands, &design);
        let report = eval(&cli, &design, parameter);
        assert_eq!(report["body_count"], 1, "{name}");
        let solid = &report["bodies"][0];
        let native = scadence_openscad::render_model(source, None)
            .result
            .unwrap();
        let (lo, hi, volume) = bounds_and_volume(&native.bodies[0].1);
        for i in 0..3 {
            near(solid["bbox"]["min"][i].as_f64().unwrap(), lo[i], 0.001);
            near(solid["bbox"]["max"][i].as_f64().unwrap(), hi[i], 0.001);
        }
        near(
            solid["volume_mm3"].as_f64().unwrap(),
            volume,
            volume * 0.001,
        );
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_replays_boolean_results_and_removed_material() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    for (name, source, variable) in [
        (
            "subtract",
            include_str!("../../../examples/subtract-pocket.scadence"),
            "pocketWidth",
        ),
        (
            "intersect",
            include_str!("../../../examples/intersect-overlap.scadence"),
            "cutterWidth",
        ),
    ] {
        let commands = temp.path().join(format!("{name}.json"));
        let design = temp.path().join(format!("{name}.sc"));
        fs::write(
            &commands,
            serde_json::to_vec(&translate::commands(source, &[]).unwrap()).unwrap(),
        )
        .unwrap();
        script(&cli, &commands, &design);
        for width in [15, 20] {
            let edited = source.replace(
                &format!("{variable} = 15"),
                &format!("{variable} = {width}"),
            );
            let native = scadence_openscad::render_model(&edited, None)
                .result
                .unwrap();
            let report = eval(&cli, &design, &format!("{variable}={width}"));
            assert_eq!(report["body_count"], 3, "{name}");
            for (id, mesh) in &native.bodies {
                let piece = report["bodies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|piece| piece["name"] == *id)
                    .unwrap();
                near(
                    piece["volume_mm3"].as_f64().unwrap(),
                    bounds_and_volume(mesh).2,
                    0.001,
                );
            }
        }
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_replays_a_three_axis_pattern_as_one_scadence_body() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    let commands = temp.path().join("pattern.json");
    let design = temp.path().join("pattern.sc");
    let source = r#"// scadence-model:1
const pitch = 15;
const seed = box({ size: [4,3,2] });
const layout = pattern(seed, { type: "linear", x: { count: 2, spacing: pitch }, y: { count: 3, distance: 12 }, z: { count: 2, spacing: -6 } });
"#;
    fs::write(
        &commands,
        serde_json::to_vec(&translate::commands(source, &[]).unwrap()).unwrap(),
    )
    .unwrap();
    script(&cli, &commands, &design);
    for pitch in [15, 20] {
        let edited = source.replace("pitch = 15", &format!("pitch = {pitch}"));
        let native = scadence_openscad::render_model(&edited, None)
            .result
            .unwrap();
        assert_eq!(native.bodies.len(), 1);
        let report = eval(&cli, &design, &format!("pitch={pitch}"));
        let piece = report["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|piece| piece["name"] == "layout")
            .unwrap();
        let (lo, hi, volume) = bounds_and_volume(&native.bodies[0].1);
        for i in 0..3 {
            near(piece["bbox"]["min"][i].as_f64().unwrap(), lo[i], 0.001);
            near(piece["bbox"]["max"][i].as_f64().unwrap(), hi[i], 0.001);
        }
        near(piece["volume_mm3"].as_f64().unwrap(), volume, 0.001);
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_splits_a_plate_at_the_moving_fixture_face() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    let commands = temp.path().join("split.json");
    let design = temp.path().join("split.sc");
    let source = include_str!("../../../examples/split-plate.scadence");
    fs::write(
        &commands,
        serde_json::to_vec(&translate::commands(source, &[]).unwrap()).unwrap(),
    )
    .unwrap();
    script(&cli, &commands, &design);
    for height in [4, 7] {
        let edited = source.replace("fixtureHeight = 4", &format!("fixtureHeight = {height}"));
        let native = scadence_openscad::render_model(&edited, None)
            .result
            .unwrap();
        let report = eval(&cli, &design, &format!("fixtureHeight={height}"));
        assert_eq!(report["body_count"], 3);
        for (id, mesh) in &native.bodies {
            let piece = report["bodies"]
                .as_array()
                .unwrap()
                .iter()
                .find(|piece| piece["name"] == *id)
                .unwrap();
            let (lo, hi, volume) = bounds_and_volume(mesh);
            near(piece["bbox"]["min"][2].as_f64().unwrap(), lo[2], 0.001);
            near(piece["bbox"]["max"][2].as_f64().unwrap(), hi[2], 0.001);
            near(piece["volume_mm3"].as_f64().unwrap(), volume, 0.001);
        }
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_solves_the_original_scadence_bracket() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    let commands = temp.path().join("native-bracket.json");
    let design = temp.path().join("native-bracket.sc");
    let baseline = scadence_openscad::render_model(BRACKET, None)
        .result
        .unwrap();
    let steps = translate::commands(BRACKET, &baseline.outline).unwrap();
    fs::write(&commands, serde_json::to_vec(&steps).unwrap()).unwrap();
    script(&cli, &commands, &design);
    for (width, param) in [(60., "width=60"), (80., "width=80")] {
        let measure = eval(&cli, &design, param);
        assert_eq!(measure["sketches"][0]["dof"], 0);
        assert_eq!(measure["body_count"], 1);
        let body = &measure["bodies"][0];
        near(body["bbox"]["max"][0].as_f64().unwrap(), width, 0.001);
        let expected = 5. * (width * 35. - 2. * std::f64::consts::PI * 4_f64.powi(2));
        near(body["volume_mm3"].as_f64().unwrap(), expected, 0.001);
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_keeps_a_bracket_face_attachment_after_reopen_and_resize() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    let commands = temp.path().join("bracket.json");
    let design = temp.path().join("bracket.sc");
    fs::write(&commands, include_str!("fixtures/solidcraft/bracket.json")).unwrap();
    let results = script(&cli, &commands, &design);
    let right = results.as_array().unwrap().last().unwrap()["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["plane_normal"] == json!([1.0, 0.0, 0.0]))
        .unwrap();
    let mut steps: Vec<Value> = serde_json::from_slice(&fs::read(&commands).unwrap()).unwrap();
    steps.extend([
        json!({"command":"sketch.create", "params":{"name":"Side", "project_edges":false, "plane":{"body":"Body1", "index":right["index"], "face":right["point"]}}}),
        json!({"command":"sketch.rectangle.two_point", "params":{"p0":[9,1], "p1":[11,3]}}),
        json!({"command":"sketch.finish", "params":{}}),
        json!({"command":"solid.extrude", "params":{"name":"Side boss", "distance":2, "operation":"new"}}),
    ]);
    fs::write(&commands, serde_json::to_vec(&steps).unwrap()).unwrap();
    script(&cli, &commands, &design);

    for (width, parameter) in [(60., "Width=60"), (80., "Width=80")] {
        let report = eval(&cli, &design, parameter);
        assert_eq!(report["body_count"], 2);
        assert_eq!(report["sketches"][0]["dof"], 0);
        let part = &report["bodies"][0];
        let boss = &report["bodies"][1];
        let num = |value: &Value| value.as_f64().unwrap();
        let source = BRACKET.replace("parameter(60,", &format!("parameter({width},"));
        let model = scadence_openscad::render_model(&source, None)
            .result
            .unwrap();
        let (_, hi, native_volume) = bounds_and_volume(&model.mesh);
        near(num(&part["bbox"]["max"][0]), hi[0], 0.001);
        // Scadence measures a faceted mesh; SolidCraft measures the exact cylinders.
        near(
            num(&part["volume_mm3"]),
            native_volume,
            native_volume * 0.0005,
        );
        near(num(&boss["bbox"]["min"][0]), width, 0.001);
        near(num(&boss["bbox"]["max"][0]), width + 2., 0.001);
        near(num(&boss["volume_mm3"]), 8., 0.001);
    }
}

#[test]
#[ignore = "requires the SolidCraft v0.77.0 CLI; set SCADENCE_TEST_SOLIDCRAFT"]
fn solidcraft_session_preserves_the_top_face_through_extrude_edit_undo_and_redo() {
    let cli = solidcraft_cli();
    let temp = tempfile::tempdir().unwrap();
    let commands = temp.path().join("extrude-session.json");
    let design = temp.path().join("extruded.sc");
    fs::write(
        &commands,
        include_str!("fixtures/solidcraft/extrude-session.json"),
    )
    .unwrap();
    let results = script(&cli, &commands, &design);
    let faces: Vec<_> = results
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|step| {
            step["faces"]
                .as_array()?
                .iter()
                .find(|face| face["plane_normal"] == json!([0.0, 0.0, 1.0]))
        })
        .collect();
    assert_eq!(faces.len(), 4);
    let name = faces[0]["name"].as_str().unwrap();
    for (face, height) in faces.into_iter().zip([11., 14., 11., 14.]) {
        assert_eq!(face["name"], name);
        near(face["point"][2].as_f64().unwrap(), height, 0.0001);
    }
}

fn solidcraft_cli() -> std::ffi::OsString {
    std::env::var_os("SCADENCE_TEST_SOLIDCRAFT").expect("set the path to solidcraft-cli v0.77.0")
}

fn eval(cli: &OsStr, design: &Path, parameter: &str) -> Value {
    serde_json::from_slice(&run(
        cli,
        &[
            "eval".as_ref(),
            design.as_os_str(),
            "--param".as_ref(),
            parameter.as_ref(),
        ],
    ))
    .unwrap()
}

fn script(cli: &OsStr, commands: &Path, design: &Path) -> Value {
    serde_json::from_slice(&run(
        cli,
        &[
            "run".as_ref(),
            commands.as_os_str(),
            "--param-check".as_ref(),
            "strict".as_ref(),
            "--save".as_ref(),
            design.as_os_str(),
            "--results".as_ref(),
        ],
    ))
    .unwrap()
}
