use std::io::{self, Write};

use super::mesh::IndexedBody;

pub(super) fn write(writer: &mut impl Write, bodies: &[IndexedBody]) -> io::Result<()> {
    writeln!(
        writer,
        "// Scadence export: evaluated geometry in millimeters, not editable feature history."
    )?;
    for body in bodies {
        writeln!(writer, "polyhedron(points = [")?;
        for (index, &[x, y, z]) in body.mesh.vertices.iter().enumerate() {
            let comma = if index + 1 == body.mesh.vertices.len() {
                ""
            } else {
                ","
            };
            writeln!(writer, "  [{x}, {y}, {z}]{comma}")?;
        }
        writeln!(writer, "], faces = [")?;
        for (index, &[a, b, c]) in body.mesh.faces.iter().enumerate() {
            let comma = if index + 1 == body.mesh.faces.len() {
                ""
            } else {
                ","
            };
            // OpenSCAD polyhedron expects clockwise faces viewed from outside.
            writeln!(writer, "  [{a}, {c}, {b}]{comma}")?;
        }
        writeln!(writer, "], convexity = 10);")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::mesh::IndexedMesh;

    #[test]
    #[ignore = "requires stock OpenSCAD; set SCADENCE_TEST_OPENSCAD to its executable"]
    fn stock_openscad_renders_the_finished_pegboard() {
        use crate::export::{Format, Source, finished_bodies};
        use scadence_viewport::Mesh;
        use std::{fs::File, io::BufWriter, process::Command};

        let input = Source {
            format: Format::Scadence,
            text: include_str!("../../../../examples/pegboard-finished.scadence").into(),
            path: None,
            overrides: Vec::new(),
        };
        let evaluated = finished_bodies(&input).unwrap();
        assert_eq!(evaluated.len(), 1);
        let body = &evaluated[0];
        let expected = measure(&body.mesh);
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("pegboard.scad");
        let stl = dir.path().join("pegboard.stl");
        let indexed = IndexedBody {
            name: body.name.clone(),
            mesh: IndexedMesh::new(&body.mesh).unwrap(),
        };
        let mut writer = BufWriter::new(File::create(&output).unwrap());
        write(&mut writer, &[indexed]).unwrap();
        writer.flush().unwrap();
        let openscad =
            std::env::var_os("SCADENCE_TEST_OPENSCAD").unwrap_or_else(|| "openscad".into());
        let rendered = Command::new(openscad)
            .args(["--export-format", "binstl", "--backend=CGAL", "-o"])
            .arg(&stl)
            .arg(&output)
            .output()
            .unwrap();
        assert!(
            rendered.status.success(),
            "{}",
            String::from_utf8_lossy(&rendered.stderr)
        );
        let stock = scadence_openscad::render_buffer(r#"import("pegboard.stl");"#, Some(&output))
            .unwrap()
            .mesh;
        let actual = measure(&stock);
        for (lo, hi) in expected.0.into_iter().zip(actual.0) {
            assert!((lo - hi).abs() < 0.001, "{expected:?} vs {actual:?}");
        }
        assert!(
            (expected.1 - actual.1).abs() / expected.1 < 0.0001,
            "{expected:?} vs {actual:?}"
        );

        fn measure(mesh: &Mesh) -> ([f64; 6], f64) {
            let mut bounds = [
                f64::INFINITY,
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for point in &mesh.positions {
                for (i, &v) in point.iter().enumerate() {
                    bounds[i] = bounds[i].min(f64::from(v));
                    bounds[i + 3] = bounds[i + 3].max(f64::from(v));
                }
            }
            let volume = mesh
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|face| {
                    let [a, b, c] = face.map(|i| mesh.positions[i as usize].map(f64::from));
                    a[0] * (b[1] * c[2] - b[2] * c[1])
                        + a[1] * (b[2] * c[0] - b[0] * c[2])
                        + a[2] * (b[0] * c[1] - b[1] * c[0])
                })
                .sum::<f64>()
                .abs()
                / 6.;
            (bounds, volume)
        }
    }

    #[test]
    fn writes_inline_geometry_with_stock_polyhedron_winding() {
        let body = IndexedBody {
            name: "Do not interpret the name as code".into(),
            mesh: IndexedMesh {
                vertices: vec![[0.125, 0., 0.], [1., 0., 0.], [1., 1., 0.]],
                faces: vec![[0, 1, 2]],
            },
        };
        let mut bytes = Vec::new();
        write(&mut bytes, &[body]).unwrap();
        let code = String::from_utf8(bytes).unwrap();
        assert!(code.contains("polyhedron(points = [\n  [0.125, 0, 0],"));
        assert!(code.contains("faces = [\n  [0, 2, 1]\n"));
        assert!(!code.contains("import(") && !code.contains("include"));
    }
}
