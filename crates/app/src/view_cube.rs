use rune::tok;
use rune::{Color, El, Shape, TextStyle, Tx, canvas, col, row, text};

use crate::{State, preview::Camera};

const SIZE: f32 = 96.0;
const SCALE: f32 = 17.0;
const CENTER: [f32; 2] = [SIZE / 2.0; 2];
// Face planes lie at ±1; their inset vertices form twelve bevels and eight corner cuts.
const FACE_EDGE: f32 = 0.75;
const AXIS_ORIGIN: [f32; 3] = [-1.0; 3];
const AXES: [(&str, Color); 3] = [
    (
        "X",
        Color {
            r: 0.95,
            g: 0.42,
            b: 0.40,
            a: 1.0,
        },
    ),
    (
        "Y",
        Color {
            r: 0.44,
            g: 0.85,
            b: 0.48,
            a: 1.0,
        },
    ),
    (
        "Z",
        Color {
            r: 0.46,
            g: 0.66,
            b: 1.0,
            a: 1.0,
        },
    ),
];

/// One nonzero coordinate is a face, two an edge, and three a corner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target([i8; 3]);

impl Target {
    fn snap(self, camera: &mut Camera) {
        let [x, y, z] = self.0.map(f32::from);
        let horizontal = x.hypot(y);
        camera.yaw = if horizontal == 0.0 {
            0.0
        } else {
            (-x).atan2(-y)
        };
        camera.pitch = (-z).atan2(horizontal);
    }
}

#[derive(Clone, Copy)]
struct Face {
    name: &'static str,
    axis: usize,
    side: i8,
}

impl Face {
    fn target(self) -> Target {
        let mut direction = [0; 3];
        direction[self.axis] = self.side;
        Target(direction)
    }

    fn label_point(self, u: f32, v: f32) -> [f32; 3] {
        let side = f32::from(self.side);
        match self.axis {
            0 => [side, side * u, v],
            1 => [-side * u, side, v],
            _ => [u, side * v, side],
        }
    }

    fn draw_label(self, mut shape: Shape, camera: &Camera, facing: f32) -> Shape {
        if facing < 0.24 {
            return shape;
        }
        let advance = 0.20;
        let width = 0.16;
        let left = -(advance * (self.name.len() - 1) as f32 + width) / 2.0;
        for (i, glyph) in self.name.bytes().enumerate() {
            for stroke in letter(glyph) {
                let points: Vec<_> = stroke
                    .iter()
                    .map(|&[x, y]| {
                        let u = left + i as f32 * advance + x * width / 2.0;
                        let v = (y - 1.5) * 0.12;
                        project(self.label_point(u, v), camera)
                    })
                    .collect();
                shape = shape.stroke(points, 0.55 + 0.3 * facing, Color::WHITE);
            }
        }
        shape
    }
}

const FACES: [Face; 6] = [
    Face {
        name: "Right",
        axis: 0,
        side: 1,
    },
    Face {
        name: "Left",
        axis: 0,
        side: -1,
    },
    Face {
        name: "Back",
        axis: 1,
        side: 1,
    },
    Face {
        name: "Front",
        axis: 1,
        side: -1,
    },
    Face {
        name: "Top",
        axis: 2,
        side: 1,
    },
    Face {
        name: "Bottom",
        axis: 2,
        side: -1,
    },
];

fn orbit([x, y, z]: [f32; 3], camera: &Camera) -> [f32; 3] {
    // Same z-up camera transform used by preview_mesh.wgsl.
    let (sy, cy) = camera.yaw.sin_cos();
    let (sp, cp) = camera.pitch.sin_cos();
    let side = sy * x + cy * y;
    [cy * x - sy * y, cp * z - sp * side, cp * side + sp * z]
}

fn project(p: [f32; 3], camera: &Camera) -> [f32; 2] {
    let [x, y, _] = orbit(p, camera);
    [CENTER[0] + x * SCALE, CENTER[1] - y * SCALE]
}

fn visible(camera: &Camera) -> impl Iterator<Item = (Face, f32)> + '_ {
    FACES.into_iter().filter_map(|face| {
        let facing = -orbit(face.target().0.map(f32::from), camera)[2];
        (facing > 0.001).then_some((face, facing))
    })
}

fn distance_sq([x, y]: [f32; 2], [a, b]: [f32; 2]) -> f32 {
    (x - a).powi(2) + (y - b).powi(2)
}

fn targets() -> impl Iterator<Item = Target> {
    (-1..=1)
        .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| Target([x, y, z]))))
        .filter(|target| target.0 != [0; 3])
}

impl Target {
    fn facing(self, camera: &Camera) -> f32 {
        let n = self.0.map(f32::from);
        -orbit(n, camera)[2] / n.iter().map(|x| x * x).sum::<f32>().sqrt()
    }

    fn polygon(self, camera: &Camera) -> Vec<[f32; 2]> {
        let axes: Vec<_> = (0..3).filter(|&i| self.0[i] != 0).collect();
        let base = self.0.map(|n| f32::from(n) * FACE_EDGE);
        let point = |axis| {
            let mut p = base;
            p[axis] = f32::from(self.0[axis]);
            p
        };
        let vertices: Vec<_> = match *axes.as_slice() {
            [a] => [
                [-FACE_EDGE, -FACE_EDGE],
                [FACE_EDGE, -FACE_EDGE],
                [FACE_EDGE, FACE_EDGE],
                [-FACE_EDGE, FACE_EDGE],
            ]
            .map(|[u, v]| {
                let mut p = point(a);
                p[(a + 1) % 3] = u;
                p[(a + 2) % 3] = v;
                p
            })
            .to_vec(),
            [a, b] => {
                let free = 3 - a - b;
                let [mut p, mut q] = [point(a), point(b)];
                p[free] = -FACE_EDGE;
                q[free] = -FACE_EDGE;
                let [mut r, mut s] = [q, p];
                r[free] = FACE_EDGE;
                s[free] = FACE_EDGE;
                vec![p, q, r, s]
            }
            [a, b, c] => vec![point(a), point(b), point(c)],
            _ => unreachable!("a cube facet has at least one signed axis"),
        };
        vertices.into_iter().map(|p| project(p, camera)).collect()
    }
}

fn inside(points: &[[f32; 2]], [x, y]: [f32; 2]) -> bool {
    let sides = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&[a, b], &[c, d])| (c - a) * (y - b) - (d - b) * (x - a));
    sides.clone().all(|side| side >= 0.0) || sides.clone().all(|side| side <= 0.0)
}

fn hit(camera: &Camera, point: [f32; 2]) -> Option<Target> {
    let mut corner = (4.5_f32.powi(2), None);
    let mut part = (0, None);
    for target in targets().filter(|target| target.facing(camera) > 0.001) {
        let polygon = target.polygon(camera);
        let rank = target.0.iter().filter(|&&n| n != 0).count();
        if rank == 3 {
            // A corner facet can be only a few points wide, especially when foreshortened.
            let center = std::array::from_fn(|i| polygon.iter().map(|p| p[i]).sum::<f32>() / 3.0);
            let distance = distance_sq(point, center);
            if distance < corner.0 {
                corner = (distance, Some(target));
            }
        }
        if rank > part.0 && inside(&polygon, point) {
            part = (rank, Some(target));
        }
    }
    corner.1.or(part.1)
}

// Compact stroke lettering on the face plane. Projecting each stroke keeps the
// labels on their faces even when the cube is seen edge-on.
fn letter(glyph: u8) -> &'static [&'static [[f32; 2]]] {
    match glyph {
        b'B' => &[
            &[
                [0., 0.],
                [0., 3.],
                [1.4, 3.],
                [2., 2.6],
                [2., 2.1],
                [1.4, 1.5],
                [0., 1.5],
            ],
            &[[1.4, 1.5], [2., 1.1], [2., 0.4], [1.4, 0.], [0., 0.]],
        ],
        b'F' => &[&[[2., 3.], [0., 3.], [0., 0.]], &[[0., 1.5], [1.6, 1.5]]],
        b'L' => &[&[[0., 3.], [0., 0.], [2., 0.]]],
        b'R' => &[
            &[
                [0., 0.],
                [0., 3.],
                [1.5, 3.],
                [2., 2.6],
                [2., 1.9],
                [1.5, 1.5],
                [0., 1.5],
            ],
            &[[1., 1.5], [2., 0.]],
        ],
        b'T' => &[&[[0., 3.], [2., 3.]], &[[1., 3.], [1., 0.]]],
        b'a' => &[&[
            [0.3, 1.9],
            [1.5, 2.],
            [2., 1.6],
            [2., 0.],
            [0.5, 0.],
            [0., 0.4],
            [0., 0.8],
            [0.5, 1.1],
            [2., 1.1],
        ]],
        b'c' => &[&[
            [2., 1.7],
            [1.6, 2.],
            [0.5, 2.],
            [0., 1.5],
            [0., 0.5],
            [0.5, 0.],
            [1.6, 0.],
            [2., 0.3],
        ]],
        b'e' => &[&[
            [0., 1.],
            [2., 1.],
            [2., 1.5],
            [1.5, 2.],
            [0.5, 2.],
            [0., 1.5],
            [0., 0.5],
            [0.5, 0.],
            [1.7, 0.],
        ]],
        b'f' => &[
            &[[0.6, 0.], [0.6, 2.6], [1.1, 3.], [1.9, 3.]],
            &[[0.1, 1.8], [1.7, 1.8]],
        ],
        b'g' => &[
            &[
                [2., 2.],
                [0.5, 2.],
                [0., 1.6],
                [0., 0.5],
                [0.5, 0.],
                [2., 0.],
            ],
            &[[2., 2.], [2., -0.5], [1.5, -0.9], [0.3, -0.9]],
        ],
        b'h' => &[
            &[[0., 0.], [0., 3.]],
            &[[0., 1.5], [0.6, 2.], [1.6, 2.], [2., 1.6], [2., 0.]],
        ],
        b'i' => &[&[[1., 0.], [1., 2.]], &[[1., 2.7], [1., 2.9]]],
        b'k' => &[&[[0., 0.], [0., 3.]], &[[2., 2.], [0., 0.9], [2., 0.]]],
        b'm' => &[
            &[[0., 0.], [0., 2.], [0.6, 2.], [1., 1.5], [1., 0.]],
            &[[1., 1.5], [1.4, 2.], [1.8, 2.], [2., 1.6], [2., 0.]],
        ],
        b'n' => &[
            &[[0., 0.], [0., 2.]],
            &[[0., 1.5], [0.6, 2.], [1.6, 2.], [2., 1.6], [2., 0.]],
        ],
        b'o' => &[&[
            [0.5, 0.],
            [0., 0.5],
            [0., 1.5],
            [0.5, 2.],
            [1.5, 2.],
            [2., 1.5],
            [2., 0.5],
            [1.5, 0.],
            [0.5, 0.],
        ]],
        b'p' => &[
            &[[0., -0.9], [0., 2.]],
            &[
                [0., 1.7],
                [0.6, 2.],
                [1.5, 2.],
                [2., 1.5],
                [2., 0.5],
                [1.5, 0.],
                [0., 0.],
            ],
        ],
        b'r' => &[&[[0., 0.], [0., 2.]], &[[0., 1.4], [0.7, 2.], [1.7, 2.]]],
        b't' => &[
            &[[0.7, 2.8], [0.7, 0.4], [1.1, 0.], [1.9, 0.]],
            &[[0.1, 1.9], [1.8, 1.9]],
        ],
        _ => &[],
    }
}

fn label(at: [f32; 2], value: &'static str, color: Color) -> El {
    row()
        .pin(Some(at[0] - 25.0), Some(at[1] - 8.0), None, None)
        .size(50.0, 16.0)
        .center()
        .inert()
        .child(
            text(value)
                .key(format!("cube-label-{value}"))
                .font(TextStyle::new(10.0, 500.0))
                .color(color),
        )
}

pub fn widget(camera: &Camera, hovered: Option<Target>) -> El {
    let theme = tok::theme(true);
    let mut shape = Shape::new();
    let face_names = visible(camera)
        .map(|(face, _)| face.name)
        .collect::<Vec<_>>()
        .join(", ");
    let mut cube = col()
        .key("view-cube")
        .pin(None, Some(9.0), Some(9.0), None)
        .size(SIZE, SIZE)
        .role("button")
        .label(format!(
            "View cube: {face_names}. Click to change orientation; double-click for the default view."
        ))
        .on_pointer_move_local(|state: &mut State, p, _| {
            state.cube_hover = state
                .tabs
                .active()
                .and_then(|tab| hit(&tab.camera, [p.x, p.y]))
        })
        .on_hover_change(|state: &mut State, hover, _| {
            if !hover {
                state.cube_hover = None;
            }
        })
        .on_press(|state: &mut State, tx: &mut Tx| {
            let Some(tab) = state.tabs.active_mut() else {
                return;
            };
            let camera = &mut tab.camera;
            if tx.press_clicks() >= 2 || tx.press_point().is_none() {
                let default = Camera::default();
                camera.yaw = default.yaw;
                camera.pitch = default.pitch;
            } else if let Some(target) = tx.press_point().and_then(|p| hit(camera, [p.x, p.y])) {
                target.snap(camera);
            }
            state.cube_hover = None;
        });
    if hovered.is_some() {
        cube = cube.cursor(rune::Cursor::Pointer);
    }

    let mut labels = Vec::new();
    let mut front_axes = Vec::new();
    let origin = project(AXIS_ORIGIN, camera);
    for (axis, (name, color)) in AXES.into_iter().enumerate() {
        let mut tip = AXIS_ORIGIN;
        tip[axis] = 1.5;
        let stroke = [origin, project(tip, camera)];
        if distance_sq(stroke[0], stroke[1]) < 9.0 {
            continue; // An axis pointing at the camera projects to a point.
        }
        if visible(camera).any(|(face, _)| face.axis != axis && face.side < 0) {
            front_axes.push((stroke, color));
        } else {
            shape = shape.stroke(stroke, 1.0, color);
        }
        tip[axis] = 1.88;
        let at = project(tip, camera);
        if hit(camera, at).is_none()
            && labels
                .iter()
                .all(|&(other, _, _)| distance_sq(other, at) >= 70.0)
        {
            labels.push((at, name, color));
        }
    }
    for target in targets().filter(|target| target.facing(camera) > 0.001) {
        let facing = target.facing(camera);
        let face = FACES.iter().find(|face| face.target() == target);
        let shade = if face.is_some() {
            0.024 + 0.052 * facing
        } else {
            0.155 + 0.13 * facing
        };
        let hovered = hovered == Some(target);
        let color = if hovered {
            Color {
                r: 0.07,
                g: 0.25 + 0.1 * facing,
                b: 0.9,
                a: 1.0,
            }
        } else {
            Color {
                r: shade,
                g: shade + 0.026,
                b: shade + 0.045,
                a: 1.0,
            }
        };
        let mut polygon = target.polygon(camera);
        shape = shape.fill(polygon.clone(), color);
        polygon.push(polygon[0]);
        let outline = if hovered {
            Color {
                r: 0.18,
                g: 0.42,
                b: 0.98,
                a: 1.0,
            }
        } else {
            theme.card_border
        };
        shape = shape.stroke(polygon, 0.75, outline);
        if let Some(face) = face {
            shape = face.draw_label(shape, camera, facing);
        }
    }
    for (stroke, color) in front_axes {
        shape = shape.stroke(stroke, 1.0, color);
    }
    cube = cube.child(
        canvas(shape)
            .pin(Some(0.0), Some(0.0), None, None)
            .size(SIZE, SIZE)
            .inert(),
    );
    for (at, text, color) in labels {
        cube = cube.child(label(at, text, color));
    }
    cube
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_views_show_and_pick_the_correct_face() {
        for face in FACES {
            let target = face.target();
            let mut camera = Camera::default();
            target.snap(&mut camera);
            assert_eq!(visible(&camera).count(), 1);
            assert_eq!(hit(&camera, CENTER), Some(target));
            assert!(hit(&camera, [0.0, 0.0]).is_none());
        }
    }

    #[test]
    fn title_case_labels_have_strokes_for_every_letter() {
        for face in FACES {
            for glyph in face.name.bytes() {
                assert!(
                    !letter(glyph).is_empty(),
                    "missing {} in {}",
                    char::from(glyph),
                    face.name
                );
            }
        }
        assert_ne!(letter(b'T'), letter(b't'));
    }

    #[test]
    fn face_letters_are_upright_in_their_own_view() {
        for face in FACES {
            let mut camera = Camera::default();
            face.target().snap(&mut camera);
            let [x, y] = project(face.label_point(0.5, 0.25), &camera);
            assert!(
                x > CENTER[0] && y < CENTER[1],
                "{} label orientation",
                face.name
            );
        }
    }

    #[test]
    fn a_border_and_corner_snap_to_diagonal_views() {
        let mut camera = Camera::default();
        Target([0, -1, 0]).snap(&mut camera);
        let center = |target: Target| {
            let poly = target.polygon(&camera);
            std::array::from_fn(|i| poly.iter().map(|p| p[i]).sum::<f32>() / poly.len() as f32)
        };
        let edge = hit(&camera, center(Target([0, -1, 1]))).unwrap();
        let corner = hit(&camera, center(Target([1, -1, 1]))).unwrap();
        assert_eq!(edge, Target([0, -1, 1]));
        assert_eq!(corner, Target([1, -1, 1]));
        let near_tip = [CENTER[0] + 0.98 * SCALE, CENTER[1] - 0.98 * SCALE];
        assert!(!inside(&corner.polygon(&camera), near_tip));
        assert_eq!(hit(&camera, near_tip), Some(corner));
        edge.snap(&mut camera);
        assert_eq!(visible(&camera).count(), 2);
        corner.snap(&mut camera);
        assert_eq!(visible(&camera).count(), 3);
    }
}
