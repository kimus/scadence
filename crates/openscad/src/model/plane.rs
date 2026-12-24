/// A right-handed sketch basis fixed to the world axes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorldPlane {
    #[default]
    Xy,
    Xz,
    Yz,
}

impl WorldPlane {
    pub const ALL: [Self; 3] = [Self::Xy, Self::Xz, Self::Yz];

    pub fn label(self) -> &'static str {
        match self {
            Self::Xy => "XY",
            Self::Xz => "XZ",
            Self::Yz => "YZ",
        }
    }

    pub fn directions(self) -> &'static str {
        match self {
            Self::Xy => "XY_DIRECTIONS",
            Self::Xz => "XZ_DIRECTIONS",
            Self::Yz => "YZ_DIRECTIONS",
        }
    }

    /// Local U, V, and normal, expressed as world unit vectors.
    pub fn axes(self) -> [[f64; 3]; 3] {
        match self {
            Self::Xy => [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            Self::Xz => [[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]],
            Self::Yz => [[0., 1., 0.], [0., 0., 1.], [1., 0., 0.]],
        }
    }

    pub(super) fn scad_transform(self) -> String {
        if self == Self::Xy {
            return String::new();
        }
        let [u, v, n] = self.axes();
        format!(
            "multmatrix([[{},{},{},0],[{},{},{},0],[{},{},{},0],[0,0,0,1]]) ",
            u[0], v[0], n[0], u[1], v[1], n[1], u[2], v[2], n[2]
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SketchPlane {
    pub orientation: WorldPlane,
    pub origin: [f64; 3],
}

impl SketchPlane {
    pub fn world(self, [u, v]: [f64; 2]) -> [f64; 3] {
        let [a, b, _] = self.orientation.axes();
        std::array::from_fn(|i| self.origin[i] + u * a[i] + v * b[i])
    }

    pub fn local(self, world: [f64; 3]) -> [f64; 2] {
        let [u, v, _] = self.orientation.axes();
        [u, v].map(|axis| (0..3).map(|i| (world[i] - self.origin[i]) * axis[i]).sum())
    }

    pub fn normal(self) -> [f64; 3] {
        self.orientation.axes()[2]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asymmetric_offset_profiles_extrude_on_all_three_world_normals() {
        for (orientation, expected) in [
            (WorldPlane::Xy, [[6., 1., 7.], [14., 6., 13.]]),
            (WorldPlane::Xz, [[6., -8., 10.], [14., -2., 15.]]),
            (WorldPlane::Yz, [[4., 0., 10.], [10., 8., 15.]]),
        ] {
            let plane = SketchPlane {
                origin: [4., -2., 7.],
                orientation,
            };
            assert_eq!(plane.local(plane.world([2., 3.])), [2., 3.]);
            let code = format!(
                r#"// scadence-model:1
const outline = sketch({{ plane: plane({{ origin: [4,-2,7], directions: {} }}),
  drawings: [rectangle({{ at: [2,3], size: [8,5] }})] }});
const plate = extrude(outline, {{ distance: 6 }});
"#,
                orientation.directions()
            );
            let result = crate::render_model(&code, None).result.unwrap();
            assert!(result.step_issues.is_empty());
            assert_eq!(result.outline[0].plane, plane);
            let mesh = &result.bodies[0].1;
            let actual = mesh.positions.iter().fold(
                [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]],
                |[lo, hi], point| {
                    [
                        std::array::from_fn(|i| lo[i].min(point[i])),
                        std::array::from_fn(|i| hi[i].max(point[i])),
                    ]
                },
            );
            assert_eq!(actual, expected, "{}", orientation.label());
        }
    }

    #[test]
    fn a_linked_yz_footprint_follows_edits_without_changing_normal() {
        let sketch = r#"// scadence-model:1
const width = 8;
const outline = sketch({ plane: plane({ origin: [4,-2,7], directions: YZ_DIRECTIONS }),
  drawings: { plate: rectangle({ at: [2,3], size: [width,5] }) } });
"#;
        let output = crate::render_model(sketch, None).result.unwrap();
        let topology = output.outline[0].topology.as_ref().unwrap();
        let index = topology.face_at([4., 4.]).unwrap();
        let paths = topology.boundary(&[index].into()).unwrap();
        let selected = crate::model::face::selection_source("outline", &paths);
        let code = format!(
            "{}const body = extrude({selected}, {{ distance: 6 }});",
            sketch.replace("width = 8", "width = 11")
        );
        let result = crate::render_model(&code, None).result.unwrap();
        assert!(result.step_issues.is_empty());
        let mesh = &result.bodies[0].1;
        assert!(mesh.positions.iter().all(|p| (4. ..=10.).contains(&p[0])));
        assert!(mesh.positions.contains(&[10., 11., 15.]));
    }
}
