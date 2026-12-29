use super::*;

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn face_references_survive_cuts_and_can_be_reselected() {
    let ui = Headless::new();
    let extra = "    aaa: line({ from:[0,0], to:[-5,-5] }),\n";
    for (plane, point, cutter) in [
        ("XY", [4., 4., 0.], "at:[3,3,-1], size:[3,3,12]"),
        ("XZ", [4., 0., 4.], "at:[3,-11,3], size:[3,12,3]"),
        ("YZ", [0., 4., 4.], "at:[-1,3,3], size:[12,3,3]"),
    ] {
        let model = ui.path(&format!("{plane}.scadence"));
        fs::write(&model, format!("// scadence-model:1\n\
const profile = sketch({{ plane: plane({{ origin:[0,0,0], directions:{plane}_DIRECTIONS }}), drawings: {{\n\
{extra}    left: line({{ from:[0,0], to:[0,20] }}),\n    diagonal: line({{ from:[0,20], to:[20,0] }}),\n    base: line({{ from:[20,0], to:[0,0] }})\n}} }});\n")).unwrap();
        let opened = open(&model);
        let view = ui.run(&format!("{plane}-sketch"), &opened, 1.12);
        let face = Projection::orbit(view.rect(), [0.; 3], 50.).screen(point);
        let view = ui.run(
            &format!("{plane}-extrude"),
            &with(
                &opened,
                [
                    click(1.05, face),
                    tap(1.32, "model-extrude"),
                    key(1.65, "Enter"),
                    menu(2.06, "file-save"),
                ],
            ),
            2.56,
        );
        let authored = fs::read_to_string(&model).unwrap();
        let extrude = authored
            .lines()
            .find(|line| line.contains(" = extrude("))
            .unwrap();
        assert!(extrude.contains("extrude(profile.face(") && !extrude.contains("aaa.line"));
        assert!(extrude.contains("\"base.line@1\"") && view.rendered());

        // The extra corner line is gone, but a legacy boundary still cites it.
        let legacy = authored
            .replace(extra, "")
            .replace("\"base.line@1\"", "\"aaa.line@0\"");
        fs::write(
            &model,
            format!(
                "{legacy}\nconst cutter = box({{ {cutter} }});\n\
const cut = subtract(body_1, cutter);\nview({{ items: {{ cutter: {{ visible: false }} }} }});\n"
            ),
        )
        .unwrap();
        let reopened = ui.run(
            &format!("{plane}-legacy-cut"),
            &with(&opened, [tap(1.10, "model-history-toggle")]),
            1.70,
        );
        assert!(reopened.rendered());
        assert!(reopened.find("history-extrusion-error").is_none());
        assert!(reopened.find("history-body-cut-error").is_none());

        if plane == "XY" {
            // Replacing an actual boundary curve must require explicit repair.
            fs::write(
                &model,
                authored.replace("    diagonal: line", "    replaced: line"),
            )
            .unwrap();
            let history = with(
                &opened,
                [
                    tap(1.05, "model-history-toggle"),
                    tap(1.35, "history-extrusion"),
                ],
            );
            let broken = ui.run("broken-real-reference", &history, 1.8);
            broken.item("history-extrusion-error");
            broken.item("model-reselect-body_1");
            let repaired = ui.run(
                "repair-real-reference",
                &with(
                    &history,
                    [
                        tap(1.78, "model-reselect-body_1"),
                        click(2.06, face),
                        tap(2.35, "model-commit-faces"),
                        menu(2.80, "file-save"),
                    ],
                ),
                3.35,
            );
            assert!(
                fs::read_to_string(&model)
                    .unwrap()
                    .contains("\"replaced.line\"")
                    && repaired.rendered()
            );
            assert!(repaired.find("history-extrusion-error").is_none());
        }
    }
}
