use super::*;

pub type WallRef = [String; 3];

#[derive(Clone, Debug)]
pub struct SketchWall {
    pub reference: WallRef,
    pub corners: [[f64; 3]; 4],
    pub normal: [f64; 3],
}

pub(super) fn read(
    model: &mut Model,
    binding: &str,
    selection: Tokens<'_>,
    distance: Range<usize>,
    declaration: Range<usize>,
) -> Result<(), String> {
    let form = "Expected body.wall([edge, start, end])";
    let target = selection.ident(0).ok_or(form)?;
    if selection.word(1) != "." || selection.word(2) != "wall" {
        return Err(form.into());
    }
    let args = selection.slice(3..selection.len()).list("(", ")")?;
    let [reference] = args.as_slice() else {
        return Err(form.into());
    };
    let wall: WallRef = serde_json::from_str(reference.text()).map_err(|_| form)?;
    let input = model
        .by_binding(target)
        .filter(|f| model.is_current(f))
        .ok_or("Wall target must be a current body")?;
    if !matches!(
        input.geometry,
        Geometry::Extrude { .. }
            | Geometry::SolidExtrude {
                sketch_backed: true,
                ..
            }
            | Geometry::WallMove { .. }
    ) {
        return Err("Wall movement needs a straight wall of a convex sketch extrusion".into());
    }
    let body = input.body.clone();
    model.consumed.insert(target.into());
    model.features.push(Feature {
        body,
        binding: binding.into(),
        declaration,
        geometry: Geometry::WallMove {
            target: target.into(),
            wall,
            distance,
        },
    });
    Ok(())
}

#[derive(Clone)]
pub(crate) struct Prism {
    plane: SketchPlane,
    height: f64,
    vertices: Vec<[f64; 2]>,
    walls: Vec<WallRef>,
}

const EPS: f64 = 1e-7;

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn unit([x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let n = x.hypot(y);
    (n.is_finite() && n > EPS).then_some([x / n, y / n])
}
fn signed_side(points: &[[f64; 2]]) -> f64 {
    cross(sub(points[1], points[0]), sub(points[2], points[1])).signum()
}

fn convex(points: &[[f64; 2]], side: f64) -> bool {
    let n = points.len();
    (0..n).all(|i| {
        let a = points[i];
        let b = points[(i + 1) % n];
        let c = points[(i + 2) % n];
        let Some(direction) = unit(sub(b, a)) else {
            return false;
        };
        cross(direction, sub(c, b)) * side > EPS
            && points
                .iter()
                .all(|&p| cross(direction, sub(p, a)) * side >= -EPS)
    })
}

impl Prism {
    pub(crate) fn new(
        plane: SketchPlane,
        height: f64,
        vertices: &[[f64; 2]],
        walls: &[WallRef],
    ) -> Option<Self> {
        (height.is_finite()
            && height > EPS
            && vertices.len() >= 3
            && vertices.len() == walls.len()
            && convex(vertices, signed_side(vertices)))
        .then(|| Self {
            plane,
            height,
            vertices: vertices.to_vec(),
            walls: walls.to_vec(),
        })
    }

    fn outward(&self, i: usize) -> [f64; 2] {
        let side = signed_side(&self.vertices);
        let [dx, dy] = unit(sub(
            self.vertices[(i + 1) % self.vertices.len()],
            self.vertices[i],
        ))
        .unwrap();
        [side * dy, -side * dx]
    }

    pub(crate) fn move_wall(mut self, wall: &WallRef, distance: f64) -> Option<Self> {
        if !distance.is_finite() || distance == 0. {
            return None;
        }
        let i = self.walls.iter().position(|key| key == wall)?;
        let n = self.vertices.len();
        let j = (i + 1) % n;
        let [a, b] = [self.vertices[i], self.vertices[j]];
        let direction = unit(sub(b, a))?;
        let outward = self.outward(i);
        let moved = [a[0] + outward[0] * distance, a[1] + outward[1] * distance];
        let intersect = |base, edge| {
            let t = cross(sub(base, moved), edge) / cross(direction, edge);
            [moved[0] + direction[0] * t, moved[1] + direction[1] * t]
        };
        let side = signed_side(&self.vertices);
        let prev = self.vertices[(i + n - 1) % n];
        let next = self.vertices[(j + 1) % n];
        let incoming = unit(sub(a, prev))?;
        let outgoing = unit(sub(next, b))?;
        let new_a = intersect(a, incoming);
        let new_b = intersect(b, outgoing);
        // A wall that crosses an adjacent vertex can appear convex again beyond the collapse.
        for (old, updated) in [
            (incoming, sub(new_a, prev)),
            (direction, sub(new_b, new_a)),
            (outgoing, sub(next, new_b)),
        ] {
            if old[0] * updated[0] + old[1] * updated[1] <= EPS {
                return None;
            }
        }
        self.vertices[i] = new_a;
        self.vertices[j] = new_b;
        convex(&self.vertices, side).then_some(self)
    }

    pub(crate) fn move_cap(
        mut self,
        face: BoxFace,
        distance: f64,
        mode: SolidExtrudeMode,
    ) -> Option<Self> {
        if !distance.is_finite()
            || distance == 0.
            || !matches!(face, BoxFace::Top | BoxFace::Bottom)
        {
            return None;
        }
        let offset = match (face, mode) {
            (BoxFace::Bottom, _) => -distance,
            (_, SolidExtrudeMode::New) => self.height,
            _ => 0.,
        };
        self.height = if mode == SolidExtrudeMode::New {
            distance
        } else {
            self.height + distance
        };
        let normal = self.plane.normal();
        for (p, n) in self.plane.origin.iter_mut().zip(normal) {
            *p += offset * n;
        }
        (self.height.is_finite() && self.height > EPS).then_some(self)
    }

    pub(crate) fn walls(&self) -> impl Iterator<Item = SketchWall> + '_ {
        self.walls.iter().enumerate().map(|(i, reference)| {
            let [a, b] = [
                self.vertices[i],
                self.vertices[(i + 1) % self.vertices.len()],
            ]
            .map(|uv| self.plane.world(uv));
            let [u, v, _] = self.plane.orientation.axes();
            let [x, y] = self.outward(i);
            let normal = std::array::from_fn(|j| x * u[j] + y * v[j]);
            let top =
                |p: [f64; 3]| std::array::from_fn(|j| p[j] + self.height * self.plane.normal()[j]);
            SketchWall {
                reference: reference.clone(),
                corners: [a, b, top(b), top(a)],
                normal,
            }
        })
    }

    pub(crate) fn corner_seams(&self) -> impl Iterator<Item = StraightSeam> + '_ {
        let n = self.vertices.len();
        let [u, v, normal] = self.plane.orientation.axes();
        (0..n).filter_map(move |i| {
            let prev = (i + n - 1) % n;
            let next = (i + 1) % n;
            let a = self.outward(prev);
            let b = self.outward(i);
            if (a[0] * b[0] + a[1] * b[1]).abs() > EPS {
                return None;
            }
            let point = self.vertices[i];
            let bottom = self.plane.world(point);
            let top = std::array::from_fn(|j| bottom[j] + self.height * normal[j]);
            let ends = [bottom, top];
            let mut walls = [self.walls[prev].clone(), self.walls[i].clone()];
            walls.sort();
            let [ax, ay] = sub(self.vertices[prev], point);
            let [bx, by] = sub(self.vertices[next], point);
            Some(StraightSeam {
                reference: SeamRef::SketchCorner { walls },
                ends,
                cut_ends: Some(ends),
                inward: [a, b].map(|[x, y]| std::array::from_fn(|j| -x * u[j] - y * v[j])),
                limit: ax.hypot(ay).min(bx.hypot(by)) * 0.5,
            })
        })
    }

    pub(crate) fn cap_positions(&self) -> (usize, f64, f64) {
        let normal = self.plane.normal();
        let axis = self.plane.orientation.axes()[2]
            .iter()
            .position(|v| *v != 0.)
            .expect("world axis");
        let bottom = self.plane.origin[axis];
        (axis, bottom, bottom + normal[axis] * self.height)
    }

    /// Outside seams of a single convex perimeter with through-openings.
    /// Do not register a movable wall prism here: wall movement would
    /// rebuild just the outer loop and fill the holes.
    pub(crate) fn perforated_seams(
        plane: SketchPlane,
        height: f64,
        paths: &[Vec<face::Point>],
        boundary: &face::Boundary,
        topology: &face::Topology,
    ) -> Vec<StraightSeam> {
        if paths.len() < 2 || !face::one_connected_profile(paths) {
            return vec![];
        }
        let Some((index, outer)) = paths.iter().enumerate().find(|(i, outer)| {
            paths
                .iter()
                .enumerate()
                .all(|(j, path)| *i == j || face::contains(outer, path[0]))
        }) else {
            return vec![];
        };
        let walls = &boundary[index];
        if !topology.straight_boundary(walls) {
            return vec![];
        }
        let Some(prism) = Self::new(plane, height, outer, walls) else {
            return vec![];
        };
        prism
            .seam_candidates()
            .chain(prism.corner_seams())
            .filter_map(|mut seam| {
                // Limit the cut before it reaches any hole; the projected distance
                // to a polygonal opening has its minimum at a boundary vertex.
                let inward = seam.inward[0];
                for point in paths
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != index)
                    .flat_map(|(_, path)| path)
                {
                    let p = plane.world(*point);
                    let clearance = |inward: [f64; 3]| {
                        (0..3)
                            .map(|i| (p[i] - seam.ends[0][i]) * inward[i])
                            .sum::<f64>()
                    };
                    if seam.cut_ends.is_some() {
                        // Conservatively keep the cut clear of the hole from either wall.
                        seam.limit = seam
                            .limit
                            .min(clearance(inward).min(clearance(seam.inward[1])));
                    } else {
                        seam.limit = seam.limit.min(clearance(inward));
                    }
                }
                (seam.limit > EPS).then_some(seam)
            })
            .collect()
    }

    pub(crate) fn seam_candidates(&self) -> impl Iterator<Item = StraightSeam> + '_ {
        self.walls().enumerate().flat_map(|(i, wall)| {
            let origin = self.vertices[i];
            let outward = self.outward(i);
            let span = self
                .vertices
                .iter()
                .map(|&p| {
                    let v = sub(origin, p);
                    v[0] * outward[0] + v[1] * outward[1]
                })
                .fold(0., f64::max);
            let limit = self.height.min(span / 2.);
            let [a, b, c, d] = wall.corners;
            [(BoxFace::Top, [d, c], -1.), (BoxFace::Bottom, [a, b], 1.)].map(|(cap, ends, sign)| {
                StraightSeam {
                    reference: SeamRef::Sketch {
                        cap,
                        wall: wall.reference.clone(),
                    },
                    ends,
                    cut_ends: None,
                    limit,
                    inward: [
                        wall.normal.map(|n| -n),
                        self.plane.normal().map(|n| sign * n),
                    ],
                }
            })
        })
    }

    pub(crate) fn reach(&self) -> f64 {
        self.walls()
            .flat_map(|wall| wall.corners)
            .map(|p| p.iter().map(|v| v.abs()).sum::<f64>())
            .fold(0., f64::max)
    }

    pub(crate) fn emit(&self) -> String {
        let [x, y, z] = self.plane.origin;
        let transform = self.plane.orientation.scad_transform();
        let polygon = face::polygon(std::slice::from_ref(&self.vertices));
        format!(
            "translate([{x},{y},{z}]) {transform}linear_extrude(height = {}) {{ {polygon} }}",
            self.height
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_wall_follows_a_vertical_sketch_through_repeated_face_moves() {
        let source = r#"// scadence-model:1
const length = 20;
const outline = sketch({ plane: plane({ origin: [0,0,0], directions: XZ_DIRECTIONS }), drawings: {
    base: line({ from: [0,0], to: [length,0] }),
    diagonal: line({ from: [length,0], to: [0,length] }),
    side: line({ from: [0,length], to: [0,0] })
} });
"#;
        let sketch = crate::render_model(source, None).result.unwrap();
        let topology = sketch.outline[0].topology.as_ref().unwrap();
        let region = topology.face_at([4., 4.]).unwrap();
        let boundary = topology.boundary(&[region].into()).unwrap();
        let selector = face::selection_source("outline", &boundary);
        let code = format!("{source}const prism = extrude({selector}, {{ distance: 6 }});\n");
        let original = crate::render_model(&code, None).result.unwrap();
        let diagonal = original.sketch_walls["prism"]
            .iter()
            .find(|wall| wall.normal[0] > 0.5 && wall.normal[2] > 0.5)
            .unwrap();
        assert_eq!(diagonal.reference[0], "diagonal.line");
        let reference = &diagonal.reference;
        let edited = format!("{code}const pulled = extrude(prism.wall({reference:?}), {{ distance: 4 }});\nconst pushed = extrude(pulled.wall({reference:?}), {{ distance: -2 }});\n")
            .replace("length = 20", "length = 24");
        let out = crate::render_model(&edited, None).result.unwrap();
        assert!(out.step_issues.is_empty());
        assert_eq!(out.bodies[0].0, "prism");
        assert!(
            out.bodies[0]
                .1
                .positions
                .iter()
                .all(|p| (-6. ..=0.).contains(&p[1]))
        );
        let max_x = out.bodies[0]
            .1
            .positions
            .iter()
            .map(|p| p[0])
            .fold(0., f32::max);
        assert!((max_x - (24. + 2. * std::f32::consts::SQRT_2)).abs() < 1e-4);
        assert!(
            out.sketch_walls["prism"]
                .iter()
                .any(|wall| &wall.reference == reference)
        );
        let invalid = edited.replace("distance: -2", "distance: -30");
        let rejected = crate::render_model(&invalid, None).result.unwrap();
        assert!(
            rejected.step_issues["pushed"]
                .message
                .contains("collapsing")
        );
    }
}
