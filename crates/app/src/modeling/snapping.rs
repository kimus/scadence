use scadence_openscad::{
    SketchOutline,
    model::face::{SnapKind, SnapSite},
};

use super::*;

const BAND: f32 = 7.;

pub(super) fn grid_step(tab: &Tab) -> Option<f64> {
    (!tab.model_ui.grid_snap_disabled).then(|| crate::preview::sketch_grid_step(tab))
}

pub(super) fn quantize(value: f64, step: f64) -> f64 {
    // Decimal grid units keep common values like 0.6 readable in source.
    let scale = 10_f64.powf((-step.log10()).ceil().max(0.));
    let value = (value / step).round() * (step * scale).round() / scale;
    if value == 0. { 0. } else { value }
}

fn sites(outline: &SketchOutline) -> impl Iterator<Item = (&SnapSite, [f64; 3])> {
    outline
        .topology
        .iter()
        .flat_map(|topology| topology.snap_sites())
        .map(move |site| (site, outline.plane.world(site.point)))
}

pub(super) fn pick(
    outline: &SketchOutline,
    projection: Projection,
    point: [f32; 2],
    eligible: impl Fn([f64; 2]) -> bool,
) -> Option<(&SnapSite, [f64; 3])> {
    sites(outline)
        .filter(|(site, _)| eligible(site.point))
        .filter_map(|(site, world)| {
            projection.segment([world; 2])?;
            let [x, y] = projection.screen(world);
            let distance = (x - point[0]).powi(2) + (y - point[1]).powi(2);
            (distance <= BAND * BAND).then_some((site, world, distance))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.kind.cmp(&b.0.kind)))
        .map(|(site, world, _)| (site, world))
}

fn marker(shape: Shape, [x, y]: [f32; 2], kind: SnapKind, hover: bool) -> Shape {
    let r = if hover { 4.5 } else { 2.8 };
    let ink = match kind {
        SnapKind::Midpoint => rune::Color::srgb(if hover { 0xe6c6ff } else { 0xb48de9 }),
        SnapKind::Intersection | SnapKind::FixedIntersection => {
            rune::Color::srgb(if hover { 0xffdf9a } else { 0xd1ae76 })
        }
        _ => rune::Color::srgb(if hover { 0xa2d7ff } else { 0x6baaf9 }),
    };
    match kind {
        SnapKind::Endpoint | SnapKind::Center => {
            let ring = (0..=16)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 16.;
                    [x + r * a.cos(), y + r * a.sin()]
                })
                .collect::<Vec<_>>();
            if kind == SnapKind::Center {
                shape.fill(ring, ink)
            } else {
                shape.stroke(ring, 1.1, ink)
            }
        }
        SnapKind::Midpoint => shape.fill(
            vec![
                [x - r, y - r],
                [x + r, y - r],
                [x + r, y + r],
                [x - r, y + r],
            ],
            ink,
        ),
        SnapKind::Intersection | SnapKind::FixedIntersection => shape
            .stroke(vec![[x - r, y], [x + r, y]], 1.2, ink)
            .stroke(vec![[x, y - r], [x, y + r]], 1.2, ink),
    }
}

pub fn overlay(tab: &Tab, kit: &Kit, size: [f32; 2]) -> Option<El> {
    if !workspace::editing(tab) {
        return None;
    }
    let hover = workspace::snap_hover(tab);
    let geometry = !tab.model_ui.snap_disabled;
    if !geometry && hover.is_none() {
        return None;
    }
    let origin = workspace::grid_plane(tab).origin;
    let outline = if geometry {
        workspace::id(tab).and_then(|id| sketch_faces::outline(tab, id))
    } else {
        None
    };
    let projection = Projection::current(tab, size);
    let mut shape = Shape::new();
    let in_view = |[x, y]: [f32; 2]| (0. ..=size[0]).contains(&x) && (0. ..=size[1]).contains(&y);
    let [x, y] = projection.screen(origin);
    if geometry && in_view([x, y]) {
        let r = 4.;
        shape = shape.fill(
            vec![[x - r, y], [x, y - r], [x + r, y], [x, y + r]],
            // Green is reserved for an explicitly locked sketch point.
            rune::Color::srgb(0xa6b0bd),
        );
    }
    for (site, world) in outline.into_iter().flat_map(sites) {
        if site.point[0].hypot(site.point[1]) < 1e-8
            || projection.segment([world; 2]).is_none()
            || hover.is_some_and(|(point, _)| point == world)
        {
            continue;
        }
        let point = projection.screen(world);
        if in_view(point) {
            shape = marker(shape, point, site.kind, false);
        }
    }
    let hint = hover.and_then(|(world, kind)| {
        let point = projection.screen(world);
        in_view(point).then_some((point, kind))
    });
    if geometry && let Some((point, kind)) = hint {
        shape = marker(shape, point, kind, true);
    }
    Some(
        col()
            .key("model-snap-overlay")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .clip_rounded(0.)
            .inert()
            .children(geometry.then(|| {
                canvas(shape)
                    .key("model-snap-markers")
                    .size(size[0], size[1])
            }))
            .children(hint.map(|([x, y], kind)| {
                row()
                    .key("model-snap-hint")
                    .pin(
                        Some((x + 10.).min((size[0] - 126.).max(0.))),
                        Some((y + 10.).min((size[1] - 24.).max(0.))),
                        None,
                        None,
                    )
                    .padding(4.)
                    .radius(4.)
                    .fill(kit.c.layer_01)
                    .child(
                        text(kind.label())
                            .font(type_::LABEL)
                            .color(tok::theme(true).text)
                            .key("model-snap-kind"),
                    )
            })),
    )
}
