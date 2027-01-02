#![forbid(unsafe_code)]

use std::io;

const MAX_FACES: usize = 1_000_000;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn from_triangles(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> io::Result<Self> {
        if triangles.is_empty() || triangles.len() > MAX_FACES {
            return Err(invalid("Facet count is empty or exceeds the preview limit"));
        }
        let capacity = triangles.len() * 3;
        let mut mesh = Self {
            positions: Vec::with_capacity(capacity),
            normals: Vec::with_capacity(capacity),
            indices: Vec::with_capacity(capacity),
        };
        for &[a, b, c] in triangles {
            let vertex = |i| -> io::Result<[f32; 3]> {
                let value = vertices
                    .get(i as usize)
                    .ok_or_else(|| invalid("Face index is out of bounds"))?;
                let position = value.map(|v| v as f32);
                if !position.iter().all(|v| v.is_finite()) {
                    return Err(invalid(
                        "Face contains coordinates outside the finite viewport range",
                    ));
                }
                Ok(position)
            };
            let [a, b, c] = [vertex(a)?, vertex(b)?, vertex(c)?];
            let edge = |from: [f32; 3], to: [f32; 3]| {
                std::array::from_fn(|i| f64::from(to[i]) - f64::from(from[i]))
            };
            let [ax, ay, az]: [f64; 3] = edge(a, b);
            let [bx, by, bz]: [f64; 3] = edge(a, c);
            let normal = [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx];
            let len = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
            if len > 0.0 {
                let first = mesh.positions.len() as u32;
                mesh.positions.extend([a, b, c]);
                mesh.normals.extend([normal.map(|n| (n / len) as f32); 3]);
                mesh.indices.extend(first..first + 3);
            }
        }
        if mesh.is_empty() {
            return Err(invalid("Mesh contains no non-degenerate triangles"));
        }
        Ok(mesh)
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_flat_shaded_vertices() {
        let mesh = Mesh::from_triangles(&[[0., 0., 0.], [2., 0., 0.], [0., 3., 0.]], &[[0, 1, 2]])
            .unwrap();
        assert_eq!(mesh.positions, [[0., 0., 0.], [2., 0., 0.], [0., 3., 0.]]);
        assert_eq!(mesh.normals, [[0., 0., 1.]; 3]);
        assert_eq!(mesh.indices, [0, 1, 2]);
    }

    #[test]
    fn rejects_empty_invalid_and_non_finite_meshes() {
        assert!(Mesh::from_triangles(&[], &[]).is_err());
        assert!(Mesh::from_triangles(&[[0.; 3]], &[[0, 1, 0]]).is_err());
        assert!(Mesh::from_triangles(&[[0.; 3]], &[[0, 0, 0]]).is_err());
        assert!(Mesh::from_triangles(&[[f64::NAN, 0., 0.]], &[[0, 0, 0]]).is_err());
        assert!(Mesh::from_triangles(&[[f64::MAX, 0., 0.]], &[[0, 0, 0]]).is_err());
    }
}
