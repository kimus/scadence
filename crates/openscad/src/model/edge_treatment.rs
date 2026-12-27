use super::*;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct BoxEdge([BoxFace; 2]);

impl BoxEdge {
    pub fn new(a: BoxFace, b: BoxFace) -> Option<Self> {
        let x = a.orientation().0;
        let y = b.orientation().0;
        (x != y).then_some(Self(if x > y { [a, b] } else { [b, a] }))
    }

    pub fn faces(self) -> [BoxFace; 2] {
        self.0
    }

    fn axes(self) -> [usize; 3] {
        let [a, b] = self.0.map(|face| face.orientation().0);
        [a, b, 3 - a - b]
    }

    pub fn fits(self, distance: f64, size: [f64; 3]) -> bool {
        let [a, b, _] = self.axes();
        distance.is_finite() && distance > 0. && 2. * distance < size[a].min(size[b])
    }

    pub fn reference(self, target: &str) -> String {
        let [a, b] = self.0.map(BoxFace::name);
        format!("{target}.edge(\"{a}\", \"{b}\")")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EdgeTreatment {
    Chamfer,
    Fillet,
}

impl EdgeTreatment {
    pub fn from_call(name: &str) -> Option<Self> {
        match name {
            "chamfer" => Some(Self::Chamfer),
            "fillet" => Some(Self::Fillet),
            _ => None,
        }
    }

    pub fn call(self) -> &'static str {
        match self {
            Self::Chamfer => "chamfer",
            Self::Fillet => "fillet",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Chamfer => "Chamfer",
            Self::Fillet => "Fillet",
        }
    }

    pub fn field(self) -> &'static str {
        match self {
            Self::Chamfer => "Distance",
            Self::Fillet => "Radius",
        }
    }

    pub fn field_key(self) -> &'static str {
        match self {
            Self::Chamfer => "distance",
            Self::Fillet => "radius",
        }
    }

    pub fn limit_message(self) -> String {
        format!(
            "{} must be positive and less than half the box width on both sides of each edge",
            self.field()
        )
    }
}

pub fn fillet_corners(edges: &[BoxEdge]) -> Result<Vec<[BoxFace; 3]>, String> {
    use BoxFace::*;
    let mut rounded = Vec::new();
    for x in [Left, Right] {
        for y in [Front, Back] {
            for z in [Bottom, Top] {
                let faces = [x, y, z];
                let count = edges
                    .iter()
                    .filter(|edge| edge.faces().iter().all(|face| faces.contains(face)))
                    .count();
                if count == 2 {
                    return Err(format!(
                        "At the {} · {} · {} corner, select all three edges or just one",
                        x.name(),
                        y.name(),
                        z.name()
                    ));
                }
                if count == 3 {
                    rounded.push(faces);
                }
            }
        }
    }
    Ok(rounded)
}

pub(super) fn read(
    model: &mut Model,
    binding: &str,
    rhs: Tokens<'_>,
    variables: &BTreeSet<&str>,
    declaration: Range<usize>,
) -> Result<(), String> {
    let kind = EdgeTreatment::from_call(rhs.word(0)).expect("edge treatment call");
    let label = kind.label();
    let key = kind.field_key();
    let args = rhs.slice(1..rhs.len()).list("(", ")")?;
    let [target, options] = args.as_slice() else {
        return Err(format!(
            "Expected {}(body, {{ edges, {key} }})",
            kind.call()
        ));
    };
    let target = target.text();
    let feature = model
        .by_binding(target)
        .filter(|f| model.is_current(f))
        .ok_or_else(|| format!("{label} requires a current body"))?;
    let options = options.options()?;
    if options.keys().any(|option| {
        !matches!(*option, "edges" | "rim" | "rims" | "seam" | "seams") && *option != key
    }) {
        return Err(format!("Unknown {label} property"));
    }
    let amount = *options
        .get(key)
        .ok_or_else(|| format!("Missing {label} {key}"))?;
    amount.validate(variables)?;
    if options.contains_key("seam") || options.contains_key("seams") {
        if options.len() != 2 {
            return Err("Choose only one type of edge reference".into());
        }
        let refs = if let Some(seam) = options.get("seam") {
            vec![*seam]
        } else {
            options["seams"].list("[", "]")?
        };
        if !(1..=64).contains(&refs.len()) {
            return Err("Select 1–64 straight seams".into());
        }
        let mut references = Vec::new();
        for seam in refs {
            let reference = read_seam(model, feature, seam)?;
            if references.contains(&reference) {
                return Err("Duplicate seam reference".into());
            }
            references.push(reference);
        }
        let body = feature.body.clone();
        model.consumed.insert(target.into());
        model.features.push(Feature {
            body,
            binding: binding.into(),
            declaration,
            geometry: Geometry::SeamTreatment {
                kind,
                target: target.into(),
                references,
                amount: amount.span(),
            },
        });
        return Ok(());
    }
    if options.contains_key("rim") || options.contains_key("rims") {
        if options.len() != 2 {
            return Err("Choose either edges, rim, or rims".into());
        }
        let mut planar = None;
        let openings = if let Some(rim) = options.get("rim") {
            if rim.text() == "\"top\"" {
                if top_rim_blank(model, feature).is_none() {
                    return Err(format!(
                        "{label} needs the complete top outer rim of a rounded box or its Subtract result"
                    ));
                }
                Vec::new()
            } else if let Ok(properties) = rim.options()
                && properties.contains_key("face")
            {
                let read = |key| {
                    properties
                        .get(key)
                        .and_then(|value| serde_json::from_str::<String>(value.text()).ok())
                };
                let face = read("face")
                    .and_then(|name| BoxFace::from_name(&name))
                    .ok_or("Expected a named planar rim face")?;
                let inner = match (properties.len(), read("loop").as_deref()) {
                    (2, Some("outer")) => false,
                    (2, Some("inner")) => true,
                    _ => return Err("Planar rim needs loop: \"outer\" or \"inner\"".into()),
                };
                planar = Some(PlanarRim { face, inner });
                Vec::new()
            } else {
                vec![rim::slots::read_slot(*rim)?]
            }
        } else {
            let entries = options["rims"].list("[", "]")?;
            if !(1..=256).contains(&entries.len()) {
                return Err("Select 1–256 opening rims".into());
            }
            entries
                .into_iter()
                .map(rim::slots::read_slot)
                .collect::<Result<Vec<_>, _>>()?
        };
        let cuts = rim::slots::available_cuts(model, feature);
        for (i, opening) in openings.iter().enumerate() {
            use rim::slots::SlotOrigin;
            match &opening.origin {
                SlotOrigin::Cut { binding, .. }
                    if !cuts.iter().any(|(cut, _)| &cut.binding == binding) =>
                {
                    return Err(
                        "Each cutter rim must reference a Subtract step on this body".into(),
                    );
                }
                SlotOrigin::Sketch { extrusion, .. }
                    if !straight_seam::sketch_ancestor(model, feature).is_some_and(|step| {
                        &step.binding == extrusion
                            && matches!(step.geometry, Geometry::Extrude { .. })
                    }) =>
                {
                    return Err(
                        "Each sketch slot rim must reference an Extrude step on this body".into(),
                    );
                }
                _ => {}
            }
            if openings[..i].iter().any(|other| {
                other.origin == opening.origin
                    && (other.end == opening.end || other.end.is_none() || opening.end.is_none())
            }) {
                return Err("Two selections reference the same opening edge".into());
            }
        }
        let body = feature.body.clone();
        model.consumed.insert(target.into());
        model.features.push(Feature {
            body,
            binding: binding.into(),
            declaration,
            geometry: Geometry::RimTreatment {
                kind,
                target: target.into(),
                amount: amount.span(),
                openings,
                planar,
            },
        });
        return Ok(());
    }
    if !feature.has_box_faces() {
        return Err(format!(
            "{label} requires a current box-shaped body or a supported rim"
        ));
    }
    let refs = options
        .get("edges")
        .ok_or_else(|| format!("Missing {label} edges"))?
        .list("[", "]")?;
    if refs.is_empty() {
        return Err(format!("Select at least one {label} edge"));
    }
    let mut edges = BTreeSet::new();
    for reference in refs {
        if reference.ident(0) != Some(target)
            || reference.word(1) != "."
            || reference.word(2) != "edge"
        {
            return Err(format!("Each {label} edge must reference the target body"));
        }
        let faces = reference.slice(3..reference.len()).list("(", ")")?;
        let [a, b] = faces.as_slice() else {
            return Err("An edge needs two adjacent box faces".into());
        };
        let face = |tokens: &Tokens<'_>| {
            serde_json::from_str::<String>(tokens.text())
                .ok()
                .and_then(|name| BoxFace::from_name(&name))
                .ok_or("Expected a quoted box face name")
        };
        let edge =
            BoxEdge::new(face(a)?, face(b)?).ok_or("An edge needs two adjacent box faces")?;
        if !edges.insert(edge) {
            return Err(format!("Duplicate {label} edge"));
        }
    }
    let edges: Vec<_> = edges.into_iter().collect();
    if kind == EdgeTreatment::Fillet {
        fillet_corners(&edges).map_err(|message| format!("Fillet: {message}"))?;
    }
    let body = feature.body.clone();
    model.consumed.insert(target.into());
    model.features.push(Feature {
        body,
        binding: binding.into(),
        declaration,
        geometry: Geometry::EdgeTreatment {
            kind,
            target: target.into(),
            edges,
            amount: amount.span(),
        },
    });
    Ok(())
}

fn read_seam(model: &Model, feature: &Feature, seam: Tokens<'_>) -> Result<SeamRef, String> {
    let form = "A seam needs two supported face references";
    let sides = seam.list("[", "]")?;
    if let [tag, first, second] = sides.as_slice()
        && tag.text() == "\"corner\""
    {
        if straight_seam::sketch_ancestor(model, feature).is_none() {
            return Err(form.into());
        }
        let wall =
            |value: &Tokens<'_>| serde_json::from_str::<WallRef>(value.text()).map_err(|_| form);
        let mut walls = [wall(first)?, wall(second)?];
        walls.sort();
        if walls[0] == walls[1] {
            return Err("A corner needs two distinct sketch walls".into());
        }
        return Ok(SeamRef::SketchCorner { walls });
    }
    let [cap, wall] = sides.as_slice() else {
        return Err(form.into());
    };
    let named = |token: &Tokens<'_>| {
        serde_json::from_str::<String>(token.text())
            .ok()
            .and_then(|name| BoxFace::from_name(&name))
    };
    let cap = named(cap)
        .filter(|face| face.orientation().0 == 2)
        .ok_or(form)?;
    Ok(if let Some(side) = named(wall) {
        if cap != BoxFace::Top
            || side.orientation().0 == 2
            || top_rim_blank(model, feature).is_none()
        {
            return Err(form.into());
        }
        SeamRef::BoxSide(side)
    } else if wall.word(0) == "{" {
        let opts = wall.options()?;
        if opts.len() != 2 {
            return Err(form.into());
        }
        let cut = opts
            .get("cut")
            .filter(|arg| arg.len() == 1)
            .and_then(|arg| arg.ident(0))
            .ok_or(form)?;
        let face = opts.get("face").and_then(named).ok_or(form)?;
        if !rim::slots::available_cuts(model, feature)
            .iter()
            .any(|(step, cutter)| {
                step.binding == cut && model.by_binding(cutter).is_some_and(Feature::has_box_faces)
            })
        {
            return Err("The seam must reference a named wall of a box cutter in this body's Subtract history".into());
        }
        SeamRef::BooleanWall {
            cap,
            cut: cut.into(),
            face,
        }
    } else {
        if straight_seam::sketch_ancestor(model, feature).is_none() {
            return Err(form.into());
        }
        let wall = serde_json::from_str::<WallRef>(wall.text()).map_err(|_| form)?;
        SeamRef::Sketch { cap, wall }
    })
}

pub(crate) fn size(model: &Model, source: &str, target: &str) -> [String; 3] {
    box_face::extents(model, source, target)
        .expect("validated box target")
        .size
}

pub(super) fn emit(
    model: &Model,
    source: &str,
    target: &str,
    edges: &[BoxEdge],
    amount: &Range<usize>,
    kind: EdgeTreatment,
) -> String {
    use std::fmt::Write as _;
    let extents = box_face::extents(model, source, target).expect("validated box target");
    let amount = &source[amount.clone()];
    let d = "scadence_setback";
    let corners = if kind == EdgeTreatment::Fillet {
        fillet_corners(edges).expect("validated corner selection")
    } else {
        vec![]
    };
    let mut code = String::new();
    if !corners.is_empty() {
        code.push_str(fillet::corner_module());
    }
    write!(
        code,
        "let({d} = ({amount})) difference() {{ scadence_body_{target}(); union() {{ "
    )
    .unwrap();
    for &corner in &corners {
        fillet::emit_corner(&mut code, &extents, corner, d);
    }
    for &edge in edges {
        let [a, b, c] = edge.axes();
        let [sa, sb] = edge.faces().map(|face| face.orientation().1);
        let end = |sign| {
            if corners.iter().any(|corner| {
                corner[c].orientation().1 == sign
                    && edge.faces().iter().all(|face| corner.contains(face))
            }) {
                "+"
            } else {
                "-"
            }
        };
        let (start, stop) = (end(-1), end(1));
        let matrix = (0..3)
            .map(|row| {
                let p = &extents.at[row];
                let w = &extents.size[row];
                // Local x/y go inward from the edge; z extends past the two end faces.
                if row == a || row == b {
                    let sign = if row == a { sa } else { sb };
                    let origin = if sign < 0 {
                        format!("({p})")
                    } else {
                        format!("({p})+({w})")
                    };
                    let x = if row == a { -sign } else { 0 };
                    let y = if row == b { -sign } else { 0 };
                    format!("[{x},{y},0,{origin}]")
                } else {
                    format!("[0,0,1,({p}){start}{d}]")
                }
            })
            .collect::<Vec<_>>()
            .join(",");
        let length = &extents.size[c];
        write!(code, "multmatrix([{matrix},[0,0,0,1]]) linear_extrude(height=({length})-({start}{d})-({stop}{d})) ").unwrap();
        if kind == EdgeTreatment::Fillet {
            write!(
                code,
                "scale([{d},{d}]) polygon({}); ",
                fillet::edge_polygon()
            )
            .unwrap();
        } else {
            write!(code, "polygon([[-{d},-{d}],[2*{d},-{d}],[-{d},2*{d}]]); ").unwrap();
        }
    }
    code.push_str("} }");
    code
}
