use std::io::{self, Write};

use super::mesh::{IndexedBody, facet_normal};

pub(super) fn write(writer: &mut impl Write, bodies: &[IndexedBody]) -> io::Result<()> {
    let count = bodies
        .iter()
        .try_fold(0u32, |count, body| {
            count.checked_add(u32::try_from(body.mesh.faces.len()).ok()?)
        })
        .ok_or_else(|| io::Error::other("Too many triangles for binary STL"))?;
    let label = b"Scadence (millimeter coordinates)";
    let mut header = [0; 80];
    header[..label.len()].copy_from_slice(label);
    writer.write_all(&header)?;
    writer.write_all(&count.to_le_bytes())?;
    for body in bodies {
        for face in &body.mesh.faces {
            let corners = face.map(|i| body.mesh.vertices[i as usize]);
            let normal =
                facet_normal(corners).ok_or_else(|| io::Error::other("Degenerate STL facet"))?;
            let mut record = [0; 50];
            let coordinates = normal.into_iter().chain(corners.into_iter().flatten());
            for (slot, value) in record.as_chunks_mut::<4>().0.iter_mut().zip(coordinates) {
                *slot = value.to_le_bytes();
            }
            writer.write_all(&record)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::mesh::IndexedMesh;

    #[test]
    fn writes_normals_and_coordinates_for_two_bodies() {
        let triangle = |x| IndexedBody {
            name: format!("Body {x}"),
            mesh: IndexedMesh {
                vertices: vec![[x, 0., 0.], [x + 1., 0., 0.], [x, 1., 0.]],
                faces: vec![[0, 1, 2]],
            },
        };
        let mut bytes = Vec::new();
        write(&mut bytes, &[triangle(0.), triangle(20.)]).unwrap();
        assert_eq!(bytes.len(), 84 + 2 * 50);
        assert_eq!(u32::from_le_bytes(bytes[80..84].try_into().unwrap()), 2);
        let f32_at = |start| f32::from_le_bytes(bytes[start..start + 4].try_into().unwrap());
        assert_eq!([f32_at(84), f32_at(88), f32_at(92)], [0., 0., 1.]);
        assert_eq!(f32_at(96), 0.);
        assert_eq!(f32_at(146), 20.);
        assert_eq!(&bytes[132..134], &[0, 0]);
    }
}
