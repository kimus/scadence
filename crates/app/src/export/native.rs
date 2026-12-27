use std::io::{self, Seek, Write};

use scadence_openscad::{model, render_for_import};

use super::{Source, mesh::IndexedMesh};

pub(super) fn evaluate(input: &Source) -> Result<IndexedMesh, String> {
    let output = render_for_import(&input.text, input.path.as_deref(), &input.overrides)?;
    if output.mesh.is_empty() {
        return Err("The OpenSCAD document did not produce a solid mesh".into());
    }
    IndexedMesh::new(&output.mesh)
}

pub(super) fn write(writer: &mut (impl Write + Seek), mesh: &IndexedMesh) -> io::Result<()> {
    write!(writer, "{}\nconst imported = ", model::STARTER)?;
    let start = writer.stream_position()?;
    writeln!(writer, "importedMesh({{ vertices: [")?;
    for (i, &[x, y, z]) in mesh.vertices.iter().enumerate() {
        let comma = if i + 1 == mesh.vertices.len() {
            ""
        } else {
            ","
        };
        writeln!(writer, "  [{x}, {y}, {z}]{comma}")?;
    }
    writeln!(writer, "], faces: [")?;
    for (i, &[a, b, c]) in mesh.faces.iter().enumerate() {
        let comma = if i + 1 == mesh.faces.len() { "" } else { "," };
        writeln!(writer, "  [{a}, {b}, {c}]{comma}")?;
    }
    write!(writer, "] }})")?;
    if writer.stream_position()? - start > model::ImportedMesh::MAX_PAYLOAD_BYTES as u64 {
        return Err(io::Error::other(
            "Imported mesh payload exceeds the size limit",
        ));
    }
    writeln!(writer, ";")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{Format, Request};
    use scadence_openscad::ParamValue;

    #[test]
    fn resolves_dependencies_from_the_snapshot_path_and_bakes_parameter_overrides() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        let output = temp.path().join("out");
        std::fs::create_dir(&project).unwrap();
        std::fs::create_dir(&output).unwrap();
        std::fs::write(
            project.join("shape.scad"),
            "module part(w) { cube([w, 3, 4]); }",
        )
        .unwrap();
        let source = project.join("body.scad");
        std::fs::write(&source, "cube(1);").unwrap();
        let input = Source {
            format: Format::OpenScad,
            text: "include <shape.scad>; width = 8; part(width);".into(),
            path: Some(source.clone()),
            overrides: vec![("width".into(), ParamValue::Number(12.))],
        };
        let destination = output.join("body.scadence");
        Request::new(input, destination.clone())
            .ok()
            .unwrap()
            .convert(false)
            .unwrap();
        assert_eq!(std::fs::read_to_string(source).unwrap(), "cube(1);");
        std::fs::remove_dir_all(project).unwrap();
        let text = std::fs::read_to_string(&destination).unwrap();
        let result = scadence_openscad::render_model(&text, Some(&destination))
            .result
            .unwrap();
        assert!(result.step_issues.is_empty());
        assert_eq!(result.bodies[0].0, "imported");
        assert_eq!(
            result.mesh.positions.iter().map(|p| p[0]).reduce(f32::max),
            Some(12.)
        );
    }

    #[test]
    fn rejects_missing_dependencies_syntax_errors_and_empty_geometry() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.scad");
        for (text, diagnostic) in [
            (
                "include <missing.scad>; cube(5);",
                "Cannot read OpenSCAD dependency",
            ),
            ("cube(;", "Syntax error"),
            ("echo(1);", "did not produce a solid mesh"),
        ] {
            let input = Source {
                format: Format::OpenScad,
                text: text.into(),
                path: Some(source.clone()),
                overrides: Vec::new(),
            };
            let output = temp.path().join("out.scadence");
            let request = Request::new(input, output.clone()).ok().unwrap();
            let error = request.convert(false).unwrap_err();
            assert!(error.contains(diagnostic), "{error}");
            assert!(!output.exists());
        }
    }
}
