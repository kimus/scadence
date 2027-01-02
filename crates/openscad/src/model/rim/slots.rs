use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SlotEnd {
    Start,
    End,
}

impl SlotEnd {
    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
        }
    }

    fn sign(self) -> f64 {
        match self {
            Self::Start => -1.,
            Self::End => 1.,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SlotRimRef {
    pub origin: SlotOrigin,
    pub end: Option<SlotEnd>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SlotOrigin {
    Cut { binding: String, index: [u32; 2] },
    Sketch { extrusion: String, drawing: String },
}

impl SlotRimRef {
    pub fn sketch_drawing(&self) -> Option<&str> {
        match &self.origin {
            SlotOrigin::Sketch { drawing, .. } => Some(drawing),
            SlotOrigin::Cut { .. } => None,
        }
    }

    pub fn source(&self) -> String {
        let end = self
            .end
            .map_or_else(String::new, |end| format!(", end: {:?}", end.name()));
        match &self.origin {
            SlotOrigin::Cut { binding, index } => {
                format!("{{ cut: {binding}, index: {index:?}{end} }}")
            }
            SlotOrigin::Sketch { extrusion, drawing } => {
                format!("{{ extrusion: {extrusion}, drawing: {drawing:?}{end} }}")
            }
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SlotRim {
    pub reference: SlotRimRef,
    pub center: [f64; 2],
    pub height: f64,
    pub thickness: f64,
    pub axis: [f64; 2],
    pub half: f64,
    pub radius: f64,
}

impl SlotRim {
    fn end_angle(&self, end: SlotEnd, point: [f64; 3], tolerance: f64) -> Option<f64> {
        let [dx, dy] = [point[0] - self.center[0], point[1] - self.center[1]];
        let [u, v] = self.axis;
        let along = end.sign() * (dx * u + dy * v) - self.half;
        let across = dy * u - dx * v;
        ((point[2] - self.height).abs() <= tolerance
            && along >= -tolerance
            && (along.hypot(across) - self.radius).abs() <= tolerance + self.radius * 0.006)
            .then(|| across.atan2(along))
    }

    pub fn matches_end(
        &self,
        end: SlotEnd,
        segments: impl IntoIterator<Item = [[f64; 3]; 2]>,
        tolerance: f64,
    ) -> bool {
        if self.half == 0. {
            return false;
        }
        let mut intervals = Vec::new();
        for [a, b] in segments {
            let (Some(a), Some(b)) = (
                self.end_angle(end, a, tolerance),
                self.end_angle(end, b, tolerance),
            ) else {
                return false;
            };
            intervals.push([a.min(b), a.max(b)]);
        }
        let limit = std::f64::consts::FRAC_PI_2;
        let epsilon = (4. * tolerance / self.radius).max(1e-5);
        intervals.sort_by(|a, b| a[0].total_cmp(&b[0]));
        intervals
            .first()
            .is_some_and(|p| (p[0] + limit).abs() <= epsilon)
            && intervals
                .last()
                .is_some_and(|p| (p[1] - limit).abs() <= epsilon)
            && intervals
                .windows(2)
                .all(|p| (p[0][1] - p[1][0]).abs() <= epsilon)
    }

    pub(crate) fn matches_mesh_lip(
        &self,
        end: Option<SlotEnd>,
        edges: &[[[f64; 3]; 2]],
        tolerance: f64,
    ) -> bool {
        if let Some(end) = end {
            return self.matches_end(
                end,
                edges.iter().copied().filter(|points| {
                    points
                        .iter()
                        .all(|p| self.end_angle(end, *p, tolerance).is_some())
                }),
                tolerance,
            );
        }
        let length: f64 = edges
            .iter()
            .filter(|points| points.iter().all(|p| self.on_lip(*p, tolerance)))
            .map(|&[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]))
            .sum();
        let perimeter = 4. * self.half + 64. * self.radius * (std::f64::consts::PI / 32.).sin();
        (length - perimeter).abs() <= 128. * tolerance
    }

    /// Select only exact edge paths that cover the complete chosen opening or end.
    pub fn edge_indices(&self, edges: &[Vec<[f64; 3]>]) -> Option<Vec<usize>> {
        let tolerance = (self.radius * 1e-5).max(1e-6);
        let end = self.reference.end;
        let mut picked = Vec::new();
        let mut segments = Vec::new();
        let mut endpoints = Vec::new();
        for (index, edge) in edges.iter().enumerate() {
            if edge.len() >= 2
                && edge
                    .windows(2)
                    .all(|p| self.contains_edge(end, [p[0], p[1]], tolerance))
            {
                picked.push(index);
                endpoints.extend([edge[0], edge[edge.len() - 1]]);
                segments.extend(edge.windows(2).map(|p| [p[0], p[1]]));
            }
        }
        let length: f64 = segments
            .iter()
            .map(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]))
            .sum();
        let complete = if let Some(end) = end {
            self.matches_end(end, segments.iter().copied(), tolerance)
        } else {
            let ideal = 4. * self.half + 2. * std::f64::consts::PI * self.radius;
            let closed = endpoints.iter().all(|a| {
                endpoints
                    .iter()
                    .filter(|b| (0..3).all(|i| (a[i] - b[i]).abs() <= tolerance))
                    .count()
                    == 2
            });
            closed && (length - ideal).abs() <= ideal * 0.02
        };
        (complete && !picked.is_empty()).then_some(picked)
    }

    pub fn contains_edge(&self, end: Option<SlotEnd>, edge: [[f64; 3]; 2], tolerance: f64) -> bool {
        edge.into_iter().all(|point| match end {
            Some(end) => self.end_angle(end, point, tolerance).is_some(),
            None => self.on_lip(point, tolerance),
        })
    }

    pub fn on_lip(&self, point: [f64; 3], tolerance: f64) -> bool {
        let [dx, dy] = [point[0] - self.center[0], point[1] - self.center[1]];
        let [u, v] = self.axis;
        let along = (dx * u + dy * v).abs();
        let across = dx * v - dy * u;
        (point[2] - self.height).abs() <= tolerance
            && (((along - self.half).max(0.)).hypot(across) - self.radius).abs()
                <= tolerance + self.radius * 0.006
    }
}

pub(in crate::model) fn read_slot(tokens: Tokens<'_>) -> Result<SlotRimRef, String> {
    let error =
        "Expected rim: { cut: subtractBinding, index: [column, row], end?: \"start\" or \"end\" }";
    let options = tokens.options().map_err(|_| error)?;
    let binding = |name| {
        options
            .get(name)
            .filter(|t| t.len() == 1)
            .and_then(|t| t.ident(0))
            .ok_or(error)
    };
    let read_end = || match options.get("end").map(|t| t.text()) {
        None => Ok(None),
        Some("\"start\"") => Ok(Some(SlotEnd::Start)),
        Some("\"end\"") => Ok(Some(SlotEnd::End)),
        _ => Err(error),
    };
    if options.contains_key("extrusion") {
        if options
            .keys()
            .any(|key| !matches!(*key, "extrusion" | "drawing" | "end"))
        {
            return Err("Expected rim: { extrusion: bodyBinding, drawing: \"slotKey\", end?: \"start\" or \"end\" }".into());
        }
        let extrusion = binding("extrusion")?.to_owned();
        let drawing = options
            .get("drawing")
            .and_then(|t| serde_json::from_str::<String>(t.text()).ok())
            .filter(|key| is_identifier(key))
            .ok_or("Sketch slot rim needs a quoted drawing key")?;
        return Ok(SlotRimRef {
            origin: SlotOrigin::Sketch { extrusion, drawing },
            end: read_end()?,
        });
    }
    let cut = options
        .get("cut")
        .filter(|t| t.len() == 1)
        .and_then(|t| t.ident(0))
        .ok_or(error)?;
    let parts = options
        .get("index")
        .ok_or(error)?
        .list("[", "]")
        .map_err(|_| error)?;
    let [x, y] = parts.as_slice() else {
        return Err(error.into());
    };
    if options
        .keys()
        .any(|key| !matches!(*key, "cut" | "index" | "end"))
    {
        return Err(error.into());
    }
    let end = read_end()?;
    let index = [
        x.text().parse().map_err(|_| error)?,
        y.text().parse().map_err(|_| error)?,
    ];
    Ok(SlotRimRef {
        origin: SlotOrigin::Cut {
            binding: cut.into(),
            index,
        },
        end,
    })
}

pub(crate) fn available_cuts<'a>(
    model: &'a Model,
    mut feature: &'a Feature,
) -> Vec<(&'a Feature, &'a str)> {
    let mut cuts = Vec::new();
    loop {
        let target = match &feature.geometry {
            Geometry::Boolean {
                op: SolidOperation::Subtract,
                target,
                cutter,
                removed: false,
            } => {
                cuts.push((feature, cutter.as_str()));
                target
            }
            Geometry::RimTreatment { target, .. } | Geometry::SeamTreatment { target, .. } => {
                target
            }
            _ => break,
        };
        let Some(next) = model.by_binding(target) else {
            break;
        };
        feature = next;
    }
    cuts
}

pub(crate) fn instances(
    model: &Model,
    source: &str,
    feature: &Feature,
    sketch_rims: &BTreeMap<&str, Vec<SlotRim>>,
    mut evaluate: impl FnMut(&[&str]) -> Option<Vec<f64>>,
) -> Vec<SlotRim> {
    let mut slots = straight_seam::sketch_ancestor(model, feature)
        .and_then(|f| sketch_rims.get(f.binding.as_str()))
        .cloned()
        .unwrap_or_default();
    let cuts = available_cuts(model, feature);
    if cuts.is_empty() {
        return slots;
    }
    let slab = straight_seam::box_slab(model, source, feature, &mut evaluate)
        .map(|(_, bottom, top)| (bottom, top))
        .or_else(|| xy_extrusion_slab(model, source, feature, &mut evaluate));
    let Some((bottom, top)) = slab else {
        return slots;
    };
    for (cut, cutter) in cuts {
        let Some(seed) = model.by_binding(cutter) else {
            continue;
        };
        let (prism, axes) = match &seed.geometry {
            Geometry::Pattern { seed, axes } if axes[2].is_none() => {
                (model.by_binding(seed), Some(axes))
            }
            _ => (Some(seed), None),
        };
        let values = match prism.map(|f| &f.geometry) {
            Some(Geometry::Cylinder { at, radius, height }) => {
                let [x, y, z] = at.each_ref().map(|r| &source[r.clone()]);
                evaluate(&[x, y, z, &source[height.clone()], &source[radius.clone()]])
                    .map(|v| [v[0], v[1], v[2], v[3], 0., v[4], 0.])
            }
            Some(Geometry::Extrude {
                sketch,
                distance,
                face,
            }) => slot_profile(
                model,
                source,
                sketch,
                distance,
                face.as_ref().map(|(_, boundary)| boundary),
                &mut evaluate,
            ),
            _ => None,
        };
        let Some([x, y, z, depth, half, radius, angle]) = values else {
            continue;
        };
        if ![x, y, z, depth, half, radius, angle]
            .into_iter()
            .all(f64::is_finite)
            || z > bottom + 1e-7
            || z + depth < top - 1e-7
            || radius <= 0.
            || half < 0.
        {
            continue;
        }
        let mut count = [1u32; 2];
        let mut spacing = [0.; 2];
        if let Some(axes) = axes {
            for i in 0..2 {
                if let Some(axis) = &axes[i] {
                    let Some(v) =
                        evaluate(&[&source[axis.count.clone()], &source[axis.distance.clone()]])
                    else {
                        count[i] = 0;
                        break;
                    };
                    if v[0] < 1. || v[0] > 4096. || v[0].fract() != 0. || !v[1].is_finite() {
                        count[i] = 0;
                        break;
                    }
                    count[i] = v[0] as u32;
                    if count[i] > 1 {
                        spacing[i] = if axis.total { v[1] / (v[0] - 1.) } else { v[1] };
                    }
                }
            }
        }
        if count[0] * count[1] > 4096 {
            continue;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        for i in 0..count[0] {
            for j in 0..count[1] {
                slots.push(SlotRim {
                    reference: SlotRimRef {
                        origin: SlotOrigin::Cut {
                            binding: cut.binding.clone(),
                            index: [i, j],
                        },
                        end: None,
                    },
                    center: [x + f64::from(i) * spacing[0], y + f64::from(j) * spacing[1]],
                    height: top,
                    axis: [cos, sin],
                    half,
                    radius,
                    thickness: top - bottom,
                });
            }
        }
    }
    slots
}

fn xy_extrusion_slab(
    model: &Model,
    source: &str,
    feature: &Feature,
    evaluate: &mut impl FnMut(&[&str]) -> Option<Vec<f64>>,
) -> Option<(f64, f64)> {
    let base = straight_seam::sketch_ancestor(model, feature)?;
    let Geometry::Extrude {
        sketch, distance, ..
    } = &base.geometry
    else {
        return None;
    };
    let sketch = model.sketch(sketch)?;
    let plane = sketch.basis([0.; 3]);
    if plane.orientation != WorldPlane::Xy {
        return None;
    }
    let z = &sketch.world_translation(model, source)[2];
    let values = evaluate(&[z, &source[distance.clone()]])?;
    let [start, distance] = values[..] else {
        return None;
    };
    let end = start + distance * plane.normal()[2];
    (start != end).then_some((start.min(end), start.max(end)))
}

/// Only complete named slot drawings used as holes in the chosen profile.
pub(crate) fn sketch_openings(
    feature: &Feature,
    sketch: &Sketch,
    source: &str,
    plane: SketchPlane,
    height: f64,
    (paths, boundary): (&[Vec<face::Point>], &face::Boundary),
    mut evaluate: impl FnMut(&[&str]) -> Option<Vec<f64>>,
) -> Vec<SlotRim> {
    if plane.normal()[2] <= 0. || !height.is_finite() || height <= 0. {
        return vec![];
    }
    paths
        .iter()
        .zip(boundary)
        .enumerate()
        .filter_map(|(i, (path, spans))| {
            let interior = paths
                .iter()
                .enumerate()
                .filter(|(j, outer)| i != *j && face::contains(outer, path[0]))
                .count()
                % 2
                == 1;
            if !interior || spans.len() != 4 {
                return None;
            }
            let key = slot_key(spans)?;
            let Drawing::Slot { fields } =
                &sketch.drawings[sketch.keys.iter().position(|k| k == key)?]
            else {
                return None;
            };
            let [x, y, width, length, angle] =
                evaluate(&fields.each_ref().map(|r| &source[r.clone()]))?
                    .try_into()
                    .ok()?;
            if width <= 0. || length <= width {
                return None;
            }
            let (sin, cos) = f64::to_radians(angle).sin_cos();
            Some(SlotRim {
                reference: SlotRimRef {
                    origin: SlotOrigin::Sketch {
                        extrusion: feature.binding.clone(),
                        drawing: key.to_owned(),
                    },
                    end: None,
                },
                center: [x + plane.origin[0], y + plane.origin[1]],
                height: plane.origin[2] + height,
                thickness: height,
                axis: [cos, sin],
                half: (length - width) * 0.5,
                radius: width * 0.5,
            })
        })
        .collect()
}

fn slot_key(spans: &[[String; 3]]) -> Option<&str> {
    let (key, _) = spans.first()?[0].rsplit_once('.')?;
    let edges: BTreeSet<_> = spans
        .iter()
        .map(|span| span[0].rsplit_once('.'))
        .collect::<Option<_>>()?;
    (edges == BTreeSet::from(["end", "lower", "start", "upper"].map(|edge| (key, edge))))
        .then_some(key)
}

fn slot_profile(
    model: &Model,
    source: &str,
    sketch: &str,
    distance: &Range<usize>,
    boundary: Option<&face::Boundary>,
    evaluate: &mut impl FnMut(&[&str]) -> Option<Vec<f64>>,
) -> Option<[f64; 7]> {
    let sketch = model
        .sketch(sketch)
        .filter(|s| s.orientation == WorldPlane::Xy && s.attachment.is_none())?;
    let index = if let Some(boundary) = boundary {
        // The already-resolved extrusion must be one closed loop on a single slot.
        // Extra drawings in the sketch do not participate in this cutter.
        let [spans] = boundary.as_slice() else {
            return None;
        };
        let key = slot_key(spans)?;
        sketch.keys.iter().position(|k| k == key)?
    } else {
        sketch.single_profile()?
    };
    let Drawing::Slot { fields } = &sketch.drawings[index] else {
        return None;
    };
    let v = evaluate(&fields.each_ref().map(|r| &source[r.clone()]))?;
    let [x, y, width, length, angle] = v[..] else {
        return None;
    };
    if length <= width {
        return None;
    }
    let [ox, oy, oz] = sketch.translation(source);
    let origin = evaluate(&[ox, oy, oz, &source[distance.clone()]])?;
    Some([
        x + origin[0],
        y + origin[1],
        origin[2],
        origin[3],
        (length - width) * 0.5,
        width * 0.5,
        angle,
    ])
}

pub(crate) fn cap_segments(mesh: &scadence_viewport::Mesh, z: f64) -> (Vec<[[f64; 3]; 2]>, f64) {
    plane_segments(mesh, 2, z)
}

pub(crate) fn plane_segments(
    mesh: &scadence_viewport::Mesh,
    axis: usize,
    plane: f64,
) -> (Vec<[[f64; 3]; 2]>, f64) {
    let tolerance = 8.
        * f64::from(f32::EPSILON)
        * mesh
            .positions
            .iter()
            .flatten()
            .map(|p| f64::from(p.abs()))
            .fold(1., f64::max);
    let mut edges = BTreeMap::<[[u32; 3]; 2], ([[f64; 3]; 2], usize)>::new();
    for ids in mesh.indices.as_chunks::<3>().0 {
        let vertices = ids.map(|i| mesh.positions[i as usize]);
        if vertices
            .iter()
            .any(|p| (f64::from(p[axis]) - plane).abs() > tolerance)
        {
            continue;
        }
        for i in 0..3 {
            let segment = [vertices[i], vertices[(i + 1) % 3]];
            let points = segment.map(|p| p.map(f64::from));
            let mut key = segment.map(|p| p.map(|x| if x == 0. { 0 } else { x.to_bits() }));
            key.sort_unstable();
            edges.entry(key).or_insert((points, 0)).1 += 1;
        }
    }
    (
        edges
            .into_values()
            .filter_map(|(points, n)| (n == 1).then_some(points))
            .collect(),
        tolerance,
    )
}

pub(in crate::model) fn emit_openings(
    target: &str,
    amount: &str,
    kind: EdgeTreatment,
    slots: &[SlotRim],
) -> String {
    let cutters = slots
        .iter()
        .map(|slot| emit_cutter(kind, slot))
        .collect::<Vec<_>>()
        .join(" ");
    format!("d={amount}; difference() {{ scadence_body_{target}(); union() {{ {cutters} }} }}")
}
fn emit_cutter(kind: EdgeTreatment, slot: &SlotRim) -> String {
    let (steps, inset) = super::profile(kind);
    let sides: &[usize] = match slot.reference.end {
        None => &[0, 1],
        Some(SlotEnd::Start) => &[1],
        Some(SlotEnd::End) => &[0],
    };
    let circle = slot.half == 0.;
    let (sides, last, angle) = if circle {
        (&[0][..], 31, "360*i/32-90")
    } else {
        (sides, 16, "180*side+180*i/16-90")
    };
    let faces = super::ring_faces((last + 1) * sides.len(), steps + 2);
    let [x, y] = slot.center;
    let [ux, uy] = slot.axis;
    let (top, half, r) = (slot.height, slot.half, slot.radius);
    // Start just inside the original cutter and end above the cap so both intersections weld cleanly.
    format!(
        "polyhedron(points=[for(level=[0:{}]) let(t=min(1,level/{steps}),
            z={top}-d+d*t+(level>{steps} ? 0.0001 : 0), radius={r}+({inset})-(1-t)*0.00001)
            for(side={sides:?},i=[0:{last}]) let(angle={angle},
                u=(side==0 ? {half} : -{half})+radius*cos(angle),v=radius*sin(angle))
            [{x}+({ux})*u-({uy})*v,{y}+({uy})*u+({ux})*v,z]], faces={faces:?});",
        steps + 1
    )
}
