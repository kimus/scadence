use scadence_openscad::{model, replay::Step};

use crate::{solid_mesh::Segment, tabs::Tab};

#[derive(Default)]
pub(crate) enum Selection {
    #[default]
    None,
    Edges(Vec<Vec<Segment>>),
}

pub(crate) fn treatment_frames(model: &model::Model, step: &Step) -> Option<usize> {
    let count = match &model.by_binding(&step.outputs[0])?.geometry {
        model::Geometry::EdgeTreatment { edges, .. } => edges.len(),
        model::Geometry::SeamTreatment { references, .. } => references.len(),
        model::Geometry::RimTreatment { openings, .. } if !openings.is_empty() => openings.len(),
        model::Geometry::RimTreatment { .. } => return Some(96),
        _ => return None,
    };
    Some(36 + count * 9)
}

impl Selection {
    pub(crate) fn for_step(tab: &Tab, model: &model::Model, step: &Step) -> Self {
        let Some(feature) = model.by_binding(&step.outputs[0]) else {
            return Self::None;
        };
        let target = match &feature.geometry {
            model::Geometry::EdgeTreatment { target, .. }
            | model::Geometry::SeamTreatment { target, .. }
            | model::Geometry::RimTreatment { target, .. } => target,
            _ => return Self::None,
        };
        let Some(target) = model.by_binding(target) else {
            return Self::None;
        };
        let id = &target.body.id;
        let surface = tab.preview.solids.get(id);
        match &feature.geometry {
            model::Geometry::EdgeTreatment { edges, .. } => {
                let Some(surface) = surface else {
                    return Self::None;
                };
                Self::Edges(
                    edges
                        .iter()
                        .filter_map(|edge| {
                            surface
                                .box_edges()
                                .find(|(candidate, _, _)| candidate == edge)
                                .map(|(_, _, segment)| vec![segment])
                        })
                        .collect(),
                )
            }
            model::Geometry::SeamTreatment { references, .. } => {
                let Some(seams) = tab.preview.straight_seams.get(id) else {
                    return Self::None;
                };
                Self::Edges(
                    references
                        .iter()
                        .filter_map(|reference| {
                            seams
                                .iter()
                                .find(|seam| &seam.reference == reference)
                                .map(|seam| vec![seam.ends.map(|point| point.map(|v| v as f32))])
                        })
                        .collect(),
                )
            }
            model::Geometry::RimTreatment {
                openings, planar, ..
            } if openings.is_empty() => {
                let Some((_, mesh)) = tab.preview.bodies.iter().find(|(body, _)| body == id) else {
                    return Self::None;
                };
                let rim = planar.unwrap_or(model::PlanarRim {
                    face: model::BoxFace::Top,
                    inner: false,
                });
                surface
                    .and_then(|surface| surface.planar_rim_edges(mesh, rim))
                    .map_or(Self::None, Self::Edges)
            }
            model::Geometry::RimTreatment { openings, .. } => {
                let Some((surface, rims)) = surface.zip(tab.preview.slot_rims.get(id)) else {
                    return Self::None;
                };
                Self::Edges(
                    openings
                        .iter()
                        .filter_map(|reference| {
                            let rim = rims
                                .iter()
                                .find(|rim| rim.reference.origin == reference.origin)?;
                            let edges = surface.opening_segments(rim, reference.end);
                            (!edges.is_empty()).then_some(edges)
                        })
                        .collect(),
                )
            }
            _ => Self::None,
        }
    }

    pub(super) fn show(&self, tab: &mut Tab, progress: f64) {
        match self {
            Self::None => {}
            Self::Edges(edges) if !edges.is_empty() => {
                let count = (progress * edges.len() as f64).ceil() as usize;
                tab.movie_visual.edge_count = Some((count, edges.len()));
                tab.movie_visual
                    .highlights
                    .extend(edges.iter().take(count).flatten().map(|edge| edge.to_vec()));
            }
            Self::Edges(_) => {}
        }
    }
}
