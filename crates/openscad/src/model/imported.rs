use std::fmt::Write as _;

use super::*;

const MAX_FACES: usize = 1_000_000;

#[derive(Debug)]
pub struct ImportedMesh {
    vertices: Vec<[f32; 3]>,
    // Counterclockwise viewed from outside, like the native viewport mesh.
    faces: Vec<[u32; 3]>,
}

impl ImportedMesh {
    pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;

    pub(super) fn read(body: Tokens<'_>) -> Result<Self, &'static str> {
        if body.text().len() > Self::MAX_PAYLOAD_BYTES {
            return Err("Imported mesh payload exceeds the size limit");
        }
        let args = body.slice(1..body.len()).list("(", ")")?;
        let [opts] = args.as_slice() else {
            return Err("Expected importedMesh({ vertices, faces })");
        };
        let opts = opts.options()?;
        if opts.len() != 2 {
            return Err("Imported mesh requires only vertices and faces");
        }
        let vertices = triples(
            *opts
                .get("vertices")
                .ok_or("Missing imported mesh vertices")?,
            MAX_FACES * 3,
            |token| {
                let number: f32 = token
                    .text()
                    .parse()
                    .map_err(|_| "Imported vertex requires a finite number")?;
                number
                    .is_finite()
                    .then_some(number)
                    .ok_or("Imported vertex requires a finite number")
            },
        )?;
        let faces = triples(
            *opts.get("faces").ok_or("Missing imported mesh faces")?,
            MAX_FACES,
            |token| {
                let index: u32 = token
                    .text()
                    .parse()
                    .map_err(|_| "Imported face index must be a nonnegative integer")?;
                ((index as usize) < vertices.len())
                    .then_some(index)
                    .ok_or("Imported face index is out of bounds")
            },
        )?;
        for face in &faces {
            let [a, b, c] = face.map(|index| vertices[index as usize].map(f64::from));
            let [x, y, z] = std::array::from_fn(|i| b[i] - a[i]);
            let [u, v, w] = std::array::from_fn(|i| c[i] - a[i]);
            if [y * w - z * v, z * u - x * w, x * v - y * u] == [0.; 3] {
                return Err("Imported mesh contains a degenerate triangle");
            }
        }
        Ok(Self { vertices, faces })
    }

    /// The file already contains the validated vertices and winding; no CAD evaluator is needed.
    pub fn viewport_mesh(&self) -> std::io::Result<scadence_viewport::Mesh> {
        let vertices: Vec<_> = self
            .vertices
            .iter()
            .map(|point| point.map(f64::from))
            .collect();
        scadence_viewport::Mesh::from_triangles(&vertices, &self.faces)
    }

    pub(super) fn reach(&self) -> f64 {
        self.vertices
            .iter()
            .map(|point| {
                point
                    .iter()
                    .map(|value| f64::from(value.abs()))
                    .sum::<f64>()
            })
            .fold(0., f64::max)
    }

    pub(super) fn scad(&self) -> String {
        let mut code = String::from("polyhedron(points=[");
        for (i, [x, y, z]) in self.vertices.iter().enumerate() {
            if i != 0 {
                code.push(',');
            }
            write!(code, "[{x},{y},{z}]").unwrap();
        }
        code.push_str("],faces=[");
        for (i, [a, b, c]) in self.faces.iter().enumerate() {
            if i != 0 {
                code.push(',');
            }
            // OpenSCAD's polyhedron uses clockwise winding viewed from outside.
            write!(code, "[{a},{c},{b}]").unwrap();
        }
        code.push_str("],convexity=10);");
        code
    }
}

fn triples<T>(
    input: Tokens<'_>,
    limit: usize,
    parse: impl Fn(Tokens<'_>) -> Result<T, &'static str>,
) -> Result<Vec<[T; 3]>, &'static str> {
    let rows = input.list("[", "]")?;
    if rows.is_empty() || rows.len() > limit {
        return Err("Imported mesh element count exceeds the supported range");
    }
    rows.into_iter()
        .map(|row| {
            let entries = row.list("[", "]")?;
            let [a, b, c] = entries.as_slice() else {
                return Err("Imported mesh elements require exactly three values");
            };
            Ok([parse(*a)?, parse(*b)?, parse(*c)?])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESH: &str = "// scadence-model:1\nconst imported = importedMesh({ vertices: [[0,0,0],[2,0,0],[0,2,0],[0,0,2]], faces: [[0,2,1],[0,1,3],[0,3,2],[1,2,3]] });";

    #[test]
    fn rejects_excess_element_counts_before_reading_vertices() {
        let source = "[[0,0,0],[1,1,1]]";
        let tokens = lex(source).unwrap();
        let list = Tokens {
            source,
            items: &tokens,
        };
        assert_eq!(
            triples::<f32>(list, 1, |_| panic!("must check the count first")),
            Err("Imported mesh element count exceeds the supported range")
        );
    }

    #[test]
    fn embedded_geometry_renders_with_its_own_body_id_and_no_analytic_faces() {
        let model = read(MESH).unwrap();
        let body = model.bodies().next().unwrap();
        assert_eq!(body.body.id, "imported");
        assert_eq!(body.body.name, "Imported Body");
        assert!(!body.has_box_faces() && !body.has_extrusion_caps(&model));
        let result = crate::render_model(MESH, None).result.unwrap();
        assert!(result.step_issues.is_empty() && result.outline.is_empty());
        assert_eq!(result.bodies.len(), 1);
        assert_eq!(result.bodies[0].0, "imported");
        assert_eq!(result.bodies[0].1.triangle_count(), 4);
    }

    #[test]
    fn accepts_inline_triangles_and_rejects_bad_payloads() {
        let model = read(MESH).unwrap();
        assert!(matches!(model.features[0].geometry, Geometry::Imported(_)));
        for (source, reason) in [
            (MESH.replace("[2,0,0]", "[1e50,0,0]"), "finite number"),
            (MESH.replace("[0,2,1]", "[0,2,4]"), "out of bounds"),
            (MESH.replace("[0,2,1]", "[0,2,2]"), "degenerate triangle"),
            (MESH.replace("[0,2,1]", "[0,2]"), "three values"),
        ] {
            let error = read(&source).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
        let empty = MESH.replace("[[0,2,1],[0,1,3],[0,3,2],[1,2,3]]", "[]");
        assert!(read(&empty).unwrap_err().contains("supported range"));
    }
}
