use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FaceAttachment {
    pub target: String,
    pub face: BoxFace,
}

impl FaceAttachment {
    pub fn source(&self) -> String {
        format!("{}.face({:?})", self.target, self.face.name())
    }
}

#[derive(Debug)]
pub struct Sketch {
    pub item: Item,
    pub declaration: Range<usize>,
    pub drawings: Vec<Drawing>,
    pub keys: Vec<String>,
    pub drawing_spans: Vec<Range<usize>>,
    pub constraints: Vec<super::sketch_constraints::Relation>,
    pub constraint_span: Option<Range<usize>>,
    pub container: Option<(Range<usize>, bool)>,
    pub origin: Option<[Range<usize>; 3]>,
    pub orientation: WorldPlane,
    pub attachment: Option<FaceAttachment>,
    pub attachment_span: Option<Range<usize>>,
}

#[derive(Debug)]
pub enum LineEnd {
    Point([Range<usize>; 2]),
    OnEdge { edge: String, at: Range<usize> },
    Center(String),
    Intersection([String; 2]),
}

#[derive(Debug)]
pub enum Drawing {
    Line {
        ends: [LineEnd; 2],
        end_spans: [Range<usize>; 2],
        construction: bool,
    },
    Rectangle {
        fields: [Range<usize>; 4],
        radius: Option<Range<usize>>,
        direction: [i8; 2],
    },
    Slot {
        fields: [Range<usize>; 5],
    },
    Circle {
        fields: [Range<usize>; 3],
    },
    Arc {
        fields: [Range<usize>; 6],
        clockwise: bool,
    },
}

pub(super) fn read_sketch(
    model: &Model,
    name: &str,
    rhs: Tokens<'_>,
    variables: &BTreeSet<&str>,
    declaration: Range<usize>,
    number: usize,
) -> Result<Sketch, String> {
    let mut attachment = None;
    let mut attachment_span = None;
    let (origin, orientation, entries, container, constraints, constraint_span) =
        if rhs.word(0) == "sketch" {
            let opts = options(rhs)?;
            if opts
                .keys()
                .any(|key| !matches!(*key, "plane" | "drawings" | "constraints"))
            {
                return Err("Unknown sketch property".into());
            }
            let (origin, orientation) = if let Some(plane) = opts.get("plane") {
                if plane.word(0) != "plane" {
                    let (target, face) = box_face::read_ref(*plane)?;
                    if !model.by_binding(target).is_some_and(Feature::has_box_faces) {
                        return Err(
                            "An attached sketch needs a named face of an earlier box step".into(),
                        );
                    }
                    attachment = Some(FaceAttachment {
                        target: target.into(),
                        face,
                    });
                    attachment_span = Some(plane.span());
                    (None, SketchPlane::from_face(face, [0.; 3]).orientation)
                } else {
                    let plane = options(*plane)?;
                    if plane
                        .keys()
                        .any(|key| !matches!(*key, "origin" | "directions"))
                    {
                        return Err("Unknown sketch plane property".into());
                    }
                    let orientation = WorldPlane::ALL
                    .into_iter()
                    .find(|basis| {
                        plane
                            .get("directions")
                            .is_some_and(|d| d.text() == basis.directions())
                    })
                    .ok_or(
                        "Sketch directions must be XY_DIRECTIONS, XZ_DIRECTIONS, or YZ_DIRECTIONS",
                    )?;
                    let origin = read_vector::<3>(&plane, "origin")?;
                    for field in origin {
                        field.validate(variables)?;
                    }
                    (Some(origin.map(Tokens::span)), orientation)
                }
            } else {
                (None, WorldPlane::Xy)
            };
            let drawings = opts.get("drawings").ok_or("Missing sketch drawings")?;
            let keyed = drawings.word(0) == "{";
            let entries = if keyed {
                let mut entries: Vec<_> = drawings
                    .options()?
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect();
                entries.sort_by_key(|(_, value)| value.span().start);
                entries
            } else {
                drawings
                    .list("[", "]")?
                    .into_iter()
                    .enumerate()
                    .map(|(i, drawing)| (format!("drawing_{}", i + 1), drawing))
                    .collect()
            };
            if entries.is_empty() {
                return Err("A sketch needs at least one drawing".into());
            }
            if entries.iter().any(|(key, _)| !is_identifier(key)) {
                return Err("Invalid drawing key".into());
            }
            let constraints = opts.get("constraints").copied();
            if constraints.is_some() && !keyed {
                return Err("Constraints require keyed drawings".into());
            }
            let relations = constraints
                .map(|entries| super::sketch_constraints::read(entries, variables))
                .transpose()?
                .unwrap_or_default();
            (
                origin,
                orientation,
                entries,
                Some((drawings.span(), keyed)),
                relations,
                constraints.map(Tokens::span),
            )
        } else {
            (
                None,
                WorldPlane::Xy,
                vec![("drawing_1".into(), rhs)],
                None,
                vec![],
                None,
            )
        };
    let drawings = entries
        .iter()
        .map(|(_, drawing)| read_drawing(*drawing, variables))
        .collect::<Result<_, _>>()?;
    let (keys, drawing_spans) = entries
        .into_iter()
        .map(|(key, value)| (key, value.span()))
        .unzip();
    Ok(Sketch {
        item: Item {
            id: name.into(),
            name: format!("Sketch {number:02}"),
            hidden: false,
        },
        declaration,
        drawings,
        keys,
        drawing_spans,
        constraints,
        constraint_span,
        container,
        origin,
        orientation,
        attachment,
        attachment_span,
    })
}

pub(super) fn options(rhs: Tokens<'_>) -> Result<Options<'_>, String> {
    if rhs.len() < 2 {
        return Err("Expected a sketch action".into());
    }
    let args = rhs.slice(1..rhs.len()).list("(", ")")?;
    let [arg] = args.as_slice() else {
        return Err("Expected one options object".into());
    };
    Ok(arg.options()?)
}

fn read_drawing(rhs: Tokens<'_>, variables: &BTreeSet<&str>) -> Result<Drawing, String> {
    let opts = options(rhs)?;
    if rhs.word(0) == "line" {
        if opts
            .keys()
            .any(|key| !matches!(*key, "from" | "to" | "construction"))
        {
            return Err("Unknown line property".into());
        }
        let end = |key| -> Result<LineEnd, String> {
            let argument = opts.get(key).ok_or("Missing line endpoint")?;
            if argument.word(0) == "{" {
                let opts = argument.options()?;
                let name = |value: Tokens<'_>| {
                    serde_json::from_str::<String>(value.text())
                        .map_err(|_| "Snap references must use quoted names")
                };
                if opts.len() == 1 {
                    if let Some(center) = opts.get("center") {
                        return Ok(LineEnd::Center(name(*center)?));
                    }
                    if let Some(value) = opts.get("intersection") {
                        let pair = value.list("[", "]")?;
                        let [a, b] = pair.as_slice() else {
                            return Err("Intersection needs two edge names".into());
                        };
                        let mut names = [name(*a)?, name(*b)?];
                        if names[0] == names[1] {
                            return Err("Intersection needs two distinct edges".into());
                        }
                        names.sort();
                        return Ok(LineEnd::Intersection(names));
                    }
                }
                if opts.len() != 2 {
                    return Err("Linked endpoint needs edge and t".into());
                }
                let edge = opts.get("edge").ok_or("Missing endpoint edge")?;
                let edge = serde_json::from_str(edge.text())
                    .map_err(|_| "Endpoint edge must be a quoted sketch edge")?;
                let t = opts.get("t").ok_or("Missing endpoint t")?;
                t.validate(variables)?;
                Ok(LineEnd::OnEdge { edge, at: t.span() })
            } else {
                let point = read_pair(&opts, key)?;
                for field in point {
                    field.validate(variables)?;
                }
                Ok(LineEnd::Point(point.map(Tokens::span)))
            }
        };
        let ends = [end("from")?, end("to")?];
        let construction = match opts.get("construction").map(|v| v.text()) {
            None | Some("false") => false,
            Some("true") => true,
            _ => return Err("Invalid construction value".into()),
        };
        let end_spans = ["from", "to"].map(|key| opts[key].span());
        return Ok(Drawing::Line {
            ends,
            end_spans,
            construction,
        });
    }
    let [x, y] = read_pair(&opts, "at")?;
    match rhs.word(0) {
        "circle" => {
            if opts.keys().any(|key| !matches!(*key, "at" | "radius")) {
                return Err("Unknown circle property".into());
            }
            let radius = opts.get("radius").copied().ok_or("Missing circle radius")?;
            let fields = [x, y, radius];
            for v in fields {
                v.validate(variables)?;
            }
            Ok(Drawing::Circle {
                fields: fields.map(Tokens::span),
            })
        }
        "arc" => {
            if opts
                .keys()
                .any(|key| !matches!(*key, "at" | "from" | "to" | "clockwise"))
            {
                return Err("Unknown arc property".into());
            }
            let [ax, ay] = read_pair(&opts, "from")?;
            let [bx, by] = read_pair(&opts, "to")?;
            let fields = [x, y, ax, ay, bx, by];
            for v in fields {
                v.validate(variables)?;
            }
            let clockwise = match opts.get("clockwise").map(|v| v.text()) {
                None | Some("false") => false,
                Some("true") => true,
                _ => return Err("Invalid clockwise value".into()),
            };
            Ok(Drawing::Arc {
                fields: fields.map(Tokens::span),
                clockwise,
            })
        }
        "rectangle" => {
            if opts
                .keys()
                .any(|key| !matches!(*key, "at" | "size" | "direction" | "cornerRadius"))
            {
                return Err("Unknown rectangle property".into());
            }
            let [w, h] = read_pair(&opts, "size")?;
            let direction = if opts.contains_key("direction") {
                let [x, y] = read_pair(&opts, "direction")?;
                let sign = |d: Tokens<'_>| match d.text().trim() {
                    "1" => Ok(1),
                    "-1" => Ok(-1),
                    _ => Err("Direction components must be 1 or -1"),
                };
                [sign(x)?, sign(y)?]
            } else {
                [1; 2]
            };
            let fields = [x, y, w, h];
            let radius = opts.get("cornerRadius").copied();
            for field in fields.into_iter().chain(radius) {
                field.validate(variables)?;
            }
            Ok(Drawing::Rectangle {
                fields: fields.map(Tokens::span),
                direction,
                radius: radius.map(Tokens::span),
            })
        }
        "slot" => {
            if opts
                .keys()
                .any(|key| !matches!(*key, "at" | "width" | "length" | "angle"))
            {
                return Err("Unknown slot property".into());
            }
            let field = |key| {
                opts.get(key)
                    .copied()
                    .ok_or_else(|| format!("Missing slot {key}"))
            };
            let fields = [x, y, field("width")?, field("length")?, field("angle")?];
            for field in fields {
                field.validate(variables)?;
            }
            Ok(Drawing::Slot {
                fields: fields.map(Tokens::span),
            })
        }
        _ => Err("Expected a line, rectangle, slot, circle, or arc drawing".into()),
    }
}

impl Sketch {
    pub(crate) fn world_translation(&self, model: &Model, source: &str) -> [String; 3] {
        let Some(attachment) = &self.attachment else {
            return self.translation(source).map(str::to_owned);
        };
        let b =
            box_face::extents(model, source, &attachment.target).expect("parsed box attachment");
        let (axis, sign) = attachment.face.orientation();
        std::array::from_fn(|i| {
            let [at, size] = [&b.at[i], &b.size[i]];
            if i != axis {
                format!("({at})+({size})/2")
            } else if sign > 0 {
                format!("({at})+({size})")
            } else {
                at.clone()
            }
        })
    }

    pub(crate) fn basis(&self, origin: [f64; 3]) -> SketchPlane {
        self.attachment.as_ref().map_or(
            SketchPlane {
                origin,
                orientation: self.orientation,
                reversed: false,
            },
            |a| SketchPlane::from_face(a.face, origin),
        )
    }

    pub fn single_profile(&self) -> Option<usize> {
        if !self.constraints.is_empty() {
            return None;
        }
        let mut closed =
            self.drawings.iter().enumerate().filter(|(_, drawing)| {
                !matches!(drawing, Drawing::Line { .. } | Drawing::Arc { .. })
            });
        let (index, _) = closed.next()?;
        closed.next().is_none().then_some(index)
    }

    pub(super) fn translation<'a>(&self, source: &'a str) -> [&'a str; 3] {
        self.origin
            .clone()
            .map_or(["0"; 3], |v| v.map(|r| source[r].trim()))
    }

    pub(super) fn bounds_fields(&self) -> impl Iterator<Item = &Range<usize>> {
        self.origin
            .iter()
            .flatten()
            .chain(self.drawings.iter().flat_map(|drawing| {
                match drawing {
                    Drawing::Rectangle { fields, .. } => fields.iter().collect::<Vec<_>>(),
                    Drawing::Line { ends, .. } => ends
                        .iter()
                        .flat_map(|end| match end {
                            LineEnd::Point(fields) => &fields[..],
                            LineEnd::OnEdge { at, .. } => std::slice::from_ref(at),
                            LineEnd::Center(_) | LineEnd::Intersection(_) => &[],
                        })
                        .collect(),
                    Drawing::Slot { fields } => fields[..4].iter().collect(),
                    Drawing::Circle { fields } => fields.iter().collect(),
                    Drawing::Arc { fields, .. } => fields.iter().collect(),
                }
            }))
    }
}

impl Drawing {
    pub(super) fn emit(&self, source: &str) -> String {
        match self {
            Self::Line { .. } | Self::Arc { .. } => String::new(),
            Self::Circle { fields } => {
                let [x, y, r] = fields.clone().map(|range| source[range].trim());
                format!(
                    "assert(({r})>0, \"Invalid circle radius\") translate([{x},{y}]) circle(r={r},$fn=64);"
                )
            }
            Self::Rectangle {
                fields,
                radius,
                direction: [dx, dy],
            } => {
                let [x, y, w, h] = fields.clone().map(|r| source[r].trim());
                let r = radius.clone().map_or("0", |r| source[r].trim());
                format!(
                    "$sw={w}; $sh={h}; $sr={r}; assert($sw>0 && $sh>0 && $sr>=0 && 2*$sr<=min($sw,$sh), \"Invalid rectangle size or cornerRadius\") translate([{x},{y}]) scale([{dx},{dy}]) if($sr==0) square([$sw,$sh]); else hull() for(u=[$sr,$sw-$sr],v=[$sr,$sh-$sr]) translate([u,v]) circle(r=$sr,$fn=32);"
                )
            }
            Self::Slot { fields } => {
                let [x, y, w, length, angle] = fields.clone().map(|r| source[r].trim());
                format!(
                    "$sw={w}; $sl={length}; assert($sw>0 && $sl>=$sw, \"Slot length must be at least its positive width\") translate([{x},{y}]) rotate({angle}) hull() for(u=[-($sl-$sw)/2,($sl-$sw)/2]) translate([u,0]) circle(d=$sw,$fn=32);"
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAWINGS: &str = "// scadence-model:1\nconst r=6;\nconst outline=sketch({drawings:[rectangle({at:[0,0],size:[60,30],cornerRadius:r})]});\nconst hole=sketch({plane:plane({origin:[0,0,-1],directions:XY_DIRECTIONS}),drawings:[slot({at:[20,12],width:5,length:15,angle:90})]});\nconst panel=extrude(outline,{distance:5});\nconst cutter=extrude(hole,{distance:7});\n";

    #[test]
    fn draws_profiles_and_extrudes_along_the_plane_normal() {
        let output = crate::render_model(DRAWINGS, None).result.unwrap();
        let slot = &output
            .bodies
            .iter()
            .find(|(id, _)| id == "cutter")
            .unwrap()
            .1;
        let bounds = |axis| {
            slot.positions
                .iter()
                .map(|pos| pos[axis])
                .fold([f32::INFINITY, f32::NEG_INFINITY], |[lo, hi], p| {
                    [lo.min(p), hi.max(p)]
                })
        };
        assert_eq!(bounds(0), [17.5, 22.5]);
        assert_eq!(bounds(1), [4.5, 19.5]);
        assert_eq!(bounds(2), [-1., 6.]);
        assert_eq!(output.outline.len(), 2);
        assert!(
            output.outline[1]
                .contours
                .iter()
                .flatten()
                .all(|p| p[2] == -1.)
        );
        let outer = &output.outline[0].contours[0];
        assert!(outer.len() > 4 && !outer.contains(&[0., 0., 0.]));
    }

    #[test]
    fn keeps_overlapping_drawings_separate_and_rejects_ambiguous_extrusion() {
        let source = "// scadence-model:1\nconst s=sketch({drawings:[rectangle({at:[0,0],size:[30,30]}),slot({at:[15,15],width:5,length:15,angle:0})]});\n";
        let preview = crate::render_model(source, None).result.unwrap();
        assert_eq!(preview.outline[0].contours.len(), 2);
        assert!(
            read(&format!("{source}const b=extrude(s,{{distance:5}});"))
                .unwrap_err()
                .contains("exactly one")
        );
        for (invalid, diagnostic) in [
            (DRAWINGS.replace("r=6", "r=16"), "cornerRadius"),
            (DRAWINGS.replace("length:15", "length:4"), "Slot length"),
        ] {
            assert!(
                crate::render_model(&invalid, None)
                    .result
                    .unwrap_err()
                    .contains(diagnostic)
            );
        }
    }
}
