use std::collections::HashMap;

use scadence_viewport::Mesh;

pub(super) struct IndexedBody {
    pub(super) name: String,
    pub(super) mesh: IndexedMesh,
}

pub(super) struct IndexedMesh {
    pub(super) vertices: Vec<[f32; 3]>,
    /// Counterclockwise when viewed from outside, as in the viewport mesh.
    pub(super) faces: Vec<[u32; 3]>,
}

impl IndexedMesh {
    pub(super) fn new(mesh: &Mesh) -> Result<Self, String> {
        let (faces, tail) = mesh.indices.as_chunks::<3>();
        if faces.is_empty() || faces.len() > 1_000_000 || !tail.is_empty() {
            return Err("Invalid export triangle count".into());
        }
        if mesh
            .positions
            .iter()
            .flatten()
            .any(|value| !value.is_finite())
        {
            return Err("Export mesh contains non-finite coordinates".into());
        }
        let mut positions = HashMap::new();
        let mut vertices = Vec::new();
        let mut indexed = Vec::with_capacity(faces.len());
        for face in faces {
            let mut corners = [[0.; 3]; 3];
            for (point, &index) in corners.iter_mut().zip(face) {
                *point = *mesh
                    .positions
                    .get(index as usize)
                    .ok_or("Export triangle index is out of bounds")?;
                *point = point.map(|value| if value == 0. { 0. } else { value });
            }
            facet_normal(corners).ok_or("Export mesh contains a degenerate triangle")?;
            indexed.push(corners.map(|point| {
                *positions.entry(point.map(f32::to_bits)).or_insert_with(|| {
                    let index = vertices.len() as u32; // At most three vertices per bounded face.
                    vertices.push(point);
                    index
                })
            }));
        }
        Ok(Self {
            vertices,
            faces: indexed,
        })
    }
}

pub(super) fn facet_normal([a, b, c]: [[f32; 3]; 3]) -> Option<[f32; 3]> {
    let edge = |from: [f32; 3], to: [f32; 3]| {
        std::array::from_fn(|i| f64::from(to[i]) - f64::from(from[i]))
    };
    let [x, y, z] = edge(a, b);
    let [u, v, w] = edge(a, c);
    let cross = [y * w - z * v, z * u - x * w, x * v - y * u];
    let norm = cross.iter().map(|value| value * value).sum::<f64>().sqrt();
    (norm.is_finite() && norm > 0.).then(|| cross.map(|value| (value / norm) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_exact_positions_within_each_mesh_without_changing_winding() {
        let points = Mesh {
            positions: vec![
                [0., -0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [-0., 0., 0.],
                [0., 1., 0.],
            ],
            indices: vec![0, 1, 2, 3, 2, 4],
            ..Default::default()
        };
        let first = IndexedMesh::new(&points).unwrap();
        let second = IndexedMesh::new(&points).unwrap();
        assert_eq!(
            first.vertices,
            [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]]
        );
        assert_eq!(first.faces, [[0, 1, 2], [0, 2, 3]]);
        assert_eq!(second.faces, first.faces); // Each body owns an independent vertex table.
        assert_eq!(
            facet_normal(first.faces[0].map(|i| first.vertices[i as usize])),
            Some([0., 0., 1.])
        );
    }

    #[test]
    fn rejects_invalid_mesh_data() {
        let mut invalid = Mesh {
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 3],
            ..Default::default()
        };
        assert!(IndexedMesh::new(&invalid).is_err());
        invalid.indices = vec![0, 1, 2, 0];
        assert!(IndexedMesh::new(&invalid).is_err());
        invalid.indices.pop();
        invalid.positions[2][0] = f32::NAN;
        assert!(IndexedMesh::new(&invalid).is_err());
        invalid.positions[2] = [2., 0., 0.];
        assert!(IndexedMesh::new(&invalid).is_err());
    }
}
