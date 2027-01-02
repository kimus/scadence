//! Scadence Script v1: a declarative JavaScript subset lowered to OpenSCAD.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use openrscad_syntax::lexer::{SpannedToken, Token, lex};

mod boolean;
mod box_face;
pub(super) mod finished_cap;
pub(super) mod move_face;
pub(super) mod planar_rim;
pub use box_face::{BoxFace, SolidExtrudeMode};
pub use move_face::{MoveHandle, MoveSlot, SlotSide};
pub use planar_rim::PlanarRim;
mod plane;
pub use plane::{SketchPlane, WorldPlane};
pub(crate) mod wall;
pub use wall::{SketchWall, WallRef};
pub(super) mod edge_treatment;
pub use edge_treatment::{BoxEdge, EdgeTreatment, fillet_corners};
#[cfg(test)]
mod chamfer_tests;
pub mod face;
mod fillet;
#[cfg(test)]
mod fillet_tests;
mod imported;
pub use imported::ImportedMesh;
pub(super) mod numeric;
mod parameter;
pub use parameter::Parameter;
mod pattern;
pub(crate) mod rim;
pub use rim::{SlotEnd, SlotRim, SlotRimRef, top_rim_blank};
pub(crate) mod straight_seam;
pub use straight_seam::{SeamRef, StraightSeam};
#[cfg(test)]
mod pegboard_test;
mod sketch;
pub mod sketch_constraints;
pub use pattern::PatternAxis;
mod split;
pub use boolean::SolidOperation;
pub use sketch::{Drawing, FaceAttachment, LineEnd, Sketch};
mod view;
pub use split::SplitPlane;
use view::View;
pub use view::{
    LightPreset, MaterialPreset, StudioCamera, StudioColor, StudioLighting, StudioMaterial,
    StudioResolution, StudioSettings,
};

const HEADER: &str = "// scadence-model:1";
pub const STARTER: &str = "// scadence-model:1\n";

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub hidden: bool,
}

impl Item {
    fn apply_view(&mut self, view: Option<&View>) {
        if let Some(item) = view.and_then(|view| view.get(&self.id)) {
            self.hidden = item.visible == Some(false);
            if let Some(name) = &item.name {
                self.name.clone_from(name);
            }
        }
    }
}

#[derive(Debug)]
pub struct Feature {
    pub body: Item,
    pub binding: String,
    pub declaration: Range<usize>,
    pub geometry: Geometry,
}

#[derive(Debug)]
pub enum Geometry {
    Imported(ImportedMesh),
    Extrude {
        sketch: String,
        distance: Range<usize>,
        face: Option<(Range<usize>, face::Boundary)>,
    },
    SolidExtrude {
        target: String,
        face: BoxFace,
        sketch_backed: bool,
        distance: Range<usize>,
        mode: SolidExtrudeMode,
    },
    MoveFace {
        target: String,
        box_backed: bool,
        faces: Vec<MoveHandle>,
        distance: Range<usize>,
    },
    WallMove {
        target: String,
        wall: WallRef,
        distance: Range<usize>,
    },
    SeamTreatment {
        kind: EdgeTreatment,
        target: String,
        references: Vec<SeamRef>,
        amount: Range<usize>,
    },
    RimTreatment {
        kind: EdgeTreatment,
        target: String,
        amount: Range<usize>,
        openings: Vec<SlotRimRef>,
        planar: Option<PlanarRim>,
    },
    EdgeTreatment {
        kind: EdgeTreatment,
        target: String,
        edges: Vec<BoxEdge>,
        amount: Range<usize>,
    },
    Cylinder {
        at: [Range<usize>; 3],
        radius: Range<usize>,
        height: Range<usize>,
    },
    Box {
        at: Option<[Range<usize>; 3]>,
        size: [Range<usize>; 3],
    },
    Split {
        target: String,
        plane: SplitPlane,
        positive: bool,
    },
    Pattern {
        seed: String,
        axes: Box<[Option<PatternAxis>; 3]>,
    },
    Boolean {
        op: SolidOperation,
        target: String,
        cutter: String,
        removed: bool,
    },
}

impl Feature {
    pub fn move_face_base<'a>(&'a self, model: &'a Model) -> Option<&'a Feature> {
        let mut step = self;
        let mut saw_finish = false;
        loop {
            let target = match &step.geometry {
                Geometry::MoveFace { target, .. } if !saw_finish => target,
                Geometry::EdgeTreatment { target, .. }
                | Geometry::SeamTreatment { target, .. }
                | Geometry::RimTreatment { target, .. } => {
                    saw_finish = true;
                    target
                }
                Geometry::SolidExtrude {
                    target,
                    sketch_backed: false,
                    mode: SolidExtrudeMode::Add,
                    ..
                } if !saw_finish => target,
                Geometry::Box { .. } => return Some(step),
                Geometry::Extrude { sketch, .. } => {
                    return model
                        .sketch(sketch)
                        .filter(|s| s.attachment.is_none())
                        .map(|_| step);
                }
                _ => return None,
            };
            step = model.by_binding(target)?;
        }
    }

    pub fn has_box_faces(&self) -> bool {
        matches!(
            self.geometry,
            Geometry::Box { .. }
                | Geometry::MoveFace {
                    box_backed: true,
                    ..
                }
                | Geometry::SolidExtrude {
                    sketch_backed: false,
                    ..
                }
        )
    }

    pub fn has_extrusion_caps(&self, model: &Model) -> bool {
        match &self.geometry {
            Geometry::Extrude { sketch, .. } => model
                .sketch(sketch)
                .is_some_and(|s| s.orientation == WorldPlane::Xy && s.attachment.is_none()),
            Geometry::SolidExtrude { sketch_backed, .. } => *sketch_backed,
            Geometry::MoveFace { target, .. } => model
                .by_binding(target)
                .is_some_and(|body| body.has_extrusion_caps(model)),
            Geometry::SeamTreatment { target, .. } | Geometry::RimTreatment { target, .. } => model
                .by_binding(target)
                .is_some_and(|body| body.has_extrusion_caps(model)),
            _ => false,
        }
    }

    pub fn uses_finished_cap(&self, model: &Model) -> bool {
        let mut step = self;
        loop {
            match &step.geometry {
                Geometry::SeamTreatment { .. }
                | Geometry::RimTreatment { .. }
                | Geometry::MoveFace { .. } => {
                    return step.has_extrusion_caps(model);
                }
                Geometry::SolidExtrude {
                    sketch_backed: true,
                    target,
                    ..
                } => {
                    let Some(previous) = model.by_binding(target) else {
                        return false;
                    };
                    step = previous;
                }
                _ => return false,
            }
        }
    }

    pub fn operation(&self) -> &'static str {
        match self.geometry {
            Geometry::Imported(_) => "Imported Geometry",
            Geometry::Extrude { .. }
            | Geometry::SolidExtrude { .. }
            | Geometry::WallMove { .. } => "Extrude",
            Geometry::MoveFace { .. } => "Move Face",
            Geometry::Box { .. } => "Box",
            Geometry::Cylinder { .. } => "Cylinder",
            Geometry::SeamTreatment { kind, .. } => kind.label(),
            Geometry::EdgeTreatment { kind, .. } | Geometry::RimTreatment { kind, .. } => {
                kind.label()
            }
            Geometry::Split { .. } => "Split",
            Geometry::Pattern { .. } => "Linear Pattern",
            Geometry::Boolean { op, .. } => op.label(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Model {
    pub sketches: Vec<Sketch>,
    pub features: Vec<Feature>,
    consumed: BTreeSet<String>,
    parameters: Vec<(String, Range<usize>)>,
    pub exposed_parameters: Vec<Parameter>,
    view: Option<View>,
    last_statement_end: usize,
    treatment_ranges: BTreeMap<String, (Range<usize>, Range<usize>)>,
}

fn at(source: &str, offset: usize, message: impl std::fmt::Display) -> String {
    format!(
        "Model error on line {}: {message}",
        super::line(source, offset)
    )
}

pub fn read(source: &str) -> Result<Model, String> {
    read_through(source, usize::MAX)
}

/// Read the model at a complete declaration boundary, retaining its view metadata.
pub fn read_through(source: &str, through: usize) -> Result<Model, String> {
    if source.lines().next().map(str::trim) != Some(HEADER) {
        return Err(at(source, 0, format!("Expected {HEADER}")));
    }
    let lexed = lex(source).map_err(|e| at(source, e.span.start, e))?;
    let all = Tokens {
        source,
        items: &lexed,
    };
    let mut model = Model::default();
    let mut variables = BTreeSet::new();
    let mut declarations = BTreeSet::new();
    let mut start = 0;
    for (end, token) in lexed.iter().enumerate() {
        // Semicolons only separate top-level statements in this subset.
        if token.token != Token::Semi {
            continue;
        }
        let statement = all.slice(start..end);
        start = end + 1;
        if statement.items.is_empty() {
            continue;
        }
        let declaration = statement.span().start..token.span.end;
        model.last_statement_end = declaration.end;
        let error = |message| at(source, declaration.start, message);
        if statement.word(0) == "view" {
            if model.view.is_some() {
                return Err(error("Only one view declaration is supported"));
            }
            let args = statement
                .slice(1..statement.len())
                .list("(", ")")
                .map_err(error)?;
            let [arg] = args.as_slice() else {
                return Err(error("Expected view({ items: { ... } })"));
            };
            model.view = Some(View::read(*arg, declaration.clone()).map_err(error)?);
            continue;
        }
        if declaration.end > through {
            continue;
        }
        if statement.word(0) == "const" && statement.word(1) == "{" {
            let end = (2..statement.len())
                .find(|&i| statement.word(i) == "}")
                .ok_or_else(|| error("Unclosed output bindings"))?;
            if statement.word(end + 1) != "=" {
                return Err(error("Expected an action after output bindings"));
            }
            let outputs = statement.slice(1..end + 1);
            let rhs = statement.slice(end + 2..statement.len());
            let result = match rhs.word(0) {
                "split" => {
                    let bindings =
                        read_bindings(outputs, ["negative", "positive"], &mut declarations)
                            .map_err(|message| at(source, declaration.start, message))?;
                    split::read_split(&mut model, &variables, rhs, bindings, declaration.clone())
                }
                call @ ("subtract" | "intersect") => {
                    let [result, removed] =
                        read_bindings(outputs, ["result", "removed"], &mut declarations)
                            .map_err(|message| at(source, declaration.start, message))?;
                    boolean::read_boolean(
                        &mut model,
                        SolidOperation::from_call(call).expect("matched solid operation"),
                        rhs,
                        result,
                        Some(removed),
                        declaration.clone(),
                    )
                }
                _ => Err("Only split, subtract, and intersect can bind two outputs".into()),
            };
            result.map_err(|message| at(source, declaration.start, message))?;
            continue;
        }
        let name = statement
            .ident(1)
            .filter(|name| {
                statement.word(0) == "const" && is_identifier(name) && statement.word(2) == "="
            })
            .ok_or_else(|| error("Expected a const declaration or view(...)"))?;
        if !declarations.insert(name) {
            return Err(at(
                source,
                declaration.start,
                format!("Duplicate name {name}"),
            ));
        }
        let full = statement.slice(3..statement.len());
        let rhs = if full.word(0) == "suppress" {
            let args = full.slice(1..full.len()).list("(", ")").map_err(error)?;
            let [inner] = args.as_slice() else {
                return Err(error("Expected suppress(fillet(...) or chamfer(...))"));
            };
            if EdgeTreatment::from_call(inner.word(0)).is_none() {
                return Err(error("Only Chamfer and Fillet can be suppressed"));
            }
            *inner
        } else {
            full
        };
        if matches!(rhs.word(0), "rectangle" | "sketch") && rhs.word(1) == "(" {
            let item = sketch::read_sketch(
                &model,
                name,
                rhs,
                &variables,
                declaration,
                model.sketches.len() + 1,
            )
            .map_err(|message| at(source, statement.span().start, message))?;
            model.sketches.push(item);
        } else if rhs.word(0) == "extrude" && rhs.word(1) == "(" {
            let (selection, options) = rhs.extrusion().map_err(error)?;
            let input = selection
                .ident(0)
                .ok_or_else(|| error("Expected a sketch or box face reference"))?;
            let opts = options.options().map_err(error)?;
            if opts
                .keys()
                .any(|key| !matches!(*key, "distance" | "result"))
            {
                return Err(error("Unknown extrusion property"));
            }
            let distance = opts
                .get("distance")
                .ok_or_else(|| error("Missing extrusion distance"))?;
            distance.validate(&variables).map_err(error)?;
            if model.sketch(input).is_none() && selection.word(2) == "wall" {
                if opts.contains_key("result") {
                    return Err(error("A wall movement resizes its body in place"));
                }
                wall::read(
                    &mut model,
                    name,
                    selection,
                    distance.span(),
                    declaration.clone(),
                )
                .map_err(|message| at(source, declaration.start, message))?;
            } else if model.sketch(input).is_none() && selection.word(2) == "face" {
                box_face::read_extrude(
                    &mut model,
                    name,
                    selection,
                    distance.span(),
                    &opts,
                    declaration.clone(),
                )
                .map_err(|message| at(source, declaration.start, message))?;
            } else {
                let profile = model.sketch(input).ok_or_else(|| {
                    at(source, declaration.start, format!("Unknown sketch {input}"))
                })?;
                let face = face::read_selection(selection)
                    .map_err(|message| at(source, selection.span().start, message))?;
                if face.is_some() && !profile.container.as_ref().is_some_and(|(_, keyed)| *keyed) {
                    return Err(error("Face selections need named sketch drawings"));
                }
                if face.is_none() && profile.single_profile().is_none() {
                    return Err(error(
                        "Extrude needs a sketch with exactly one closed drawing",
                    ));
                }
                let body = read_result(name, &opts, model.features.len() + 1).map_err(error)?;
                model.features.push(Feature {
                    body,
                    binding: name.to_owned(),
                    declaration,
                    geometry: Geometry::Extrude {
                        sketch: input.into(),
                        distance: distance.span(),
                        face,
                    },
                });
            }
        } else if rhs.word(0) == "moveFace" && rhs.word(1) == "(" {
            move_face::read(&mut model, name, rhs, &variables, declaration.clone())
                .map_err(|message| at(source, statement.span().start, message))?;
        } else if rhs.word(0) == "importedMesh" && rhs.word(1) == "(" {
            let mesh = ImportedMesh::read(rhs).map_err(error)?;
            model.features.push(Feature {
                body: Item {
                    id: name.into(),
                    name: "Imported Body".into(),
                    hidden: false,
                },
                binding: name.into(),
                declaration,
                geometry: Geometry::Imported(mesh),
            });
        } else if rhs.word(0) == "cylinder" && rhs.word(1) == "(" {
            let args = rhs.slice(1..rhs.len()).list("(", ")").map_err(error)?;
            let [properties] = args.as_slice() else {
                return Err(error("Expected cylinder({ at, radius, height })"));
            };
            let opts = properties.options().map_err(error)?;
            if opts
                .keys()
                .any(|key| !matches!(*key, "at" | "radius" | "height" | "result"))
            {
                return Err(error("Unknown cylinder property"));
            }
            let at = read_vector::<3>(&opts, "at").map_err(error)?;
            let radius = opts
                .get("radius")
                .ok_or_else(|| error("Missing cylinder radius"))?;
            let height = opts
                .get("height")
                .ok_or_else(|| error("Missing cylinder height"))?;
            for field in at.into_iter().chain([*radius, *height]) {
                field.validate(&variables).map_err(error)?;
            }
            let body = read_result(name, &opts, model.features.len() + 1).map_err(error)?;
            model.features.push(Feature {
                body,
                binding: name.into(),
                declaration,
                geometry: Geometry::Cylinder {
                    at: at.map(Tokens::span),
                    radius: radius.span(),
                    height: height.span(),
                },
            });
        } else if rhs.word(0) == "box" && rhs.word(1) == "(" {
            let args = rhs.slice(1..rhs.len()).list("(", ")").map_err(error)?;
            let [options] = args.as_slice() else {
                return Err(error("Expected box({ at, size, result })"));
            };
            let opts = options.options().map_err(error)?;
            if opts
                .keys()
                .any(|key| !matches!(*key, "at" | "size" | "result"))
            {
                return Err(error("Unknown box property"));
            }
            let at = opts
                .contains_key("at")
                .then(|| read_vector::<3>(&opts, "at"))
                .transpose()
                .map_err(error)?;
            let size = read_vector(&opts, "size").map_err(error)?;
            for field in at.into_iter().flatten().chain(size) {
                field.validate(&variables).map_err(error)?;
            }
            let body = read_result(name, &opts, model.features.len() + 1).map_err(error)?;
            model.features.push(Feature {
                body,
                binding: name.to_owned(),
                declaration,
                geometry: Geometry::Box {
                    at: at.map(|v| v.map(Tokens::span)),
                    size: size.map(Tokens::span),
                },
            });
        } else if EdgeTreatment::from_call(rhs.word(0)).is_some() && rhs.word(1) == "(" {
            edge_treatment::read(&mut model, name, rhs, &variables, declaration.clone())
                .map_err(|message| at(source, declaration.start, message))?;
            model
                .treatment_ranges
                .insert(name.to_owned(), (full.span(), rhs.span()));
        } else if rhs.word(0) == "pattern" && rhs.word(1) == "(" {
            pattern::read_pattern(&mut model, name, rhs, &variables, declaration.clone())
                .map_err(|message| at(source, declaration.start, message))?;
        } else if let Some(op) =
            SolidOperation::from_call(rhs.word(0)).filter(|_| rhs.word(1) == "(")
        {
            boolean::read_boolean(&mut model, op, rhs, name, None, declaration.clone())
                .map_err(|message| at(source, declaration.start, message))?;
        } else {
            let span = if rhs.word(0) == "parameter" && rhs.word(1) == "(" {
                let parameter = Parameter::read(name, rhs).map_err(error)?;
                let span = parameter.literal.clone();
                model.exposed_parameters.push(parameter);
                span
            } else {
                rhs.validate(&variables).map_err(error)?;
                rhs.span()
            };
            variables.insert(name);
            model.parameters.push((name.to_owned(), span));
        }
    }
    if let Some(token) = lexed.get(start) {
        return Err(at(
            source,
            token.span.start,
            "End the statement with a semicolon",
        ));
    }
    for sketch in &mut model.sketches {
        sketch.item.apply_view(model.view.as_ref());
    }
    let mut resolved = BTreeMap::<String, String>::new();
    for feature in &mut model.features {
        if let Geometry::Split { target, .. }
        | Geometry::Boolean { target, .. }
        | Geometry::SeamTreatment { target, .. }
        | Geometry::RimTreatment { target, .. }
        | Geometry::EdgeTreatment { target, .. }
        | Geometry::WallMove { target, .. }
        | Geometry::MoveFace { target, .. }
        | Geometry::SolidExtrude {
            target,
            mode: SolidExtrudeMode::Add,
            ..
        } = &feature.geometry
            && let Some(name) = resolved.get(target)
        {
            feature.body.name = name.clone();
        }
        feature.body.apply_view(model.view.as_ref());
        resolved.insert(feature.binding.clone(), feature.body.name.clone());
    }
    Ok(model)
}

pub fn inputs(feature: &Feature) -> impl Iterator<Item = &str> {
    let [a, b] = match &feature.geometry {
        Geometry::Split { target, plane, .. } => [
            Some(target.as_str()),
            match plane {
                SplitPlane::Face { binding, .. } => Some(binding.as_str()),
                _ => None,
            },
        ],
        Geometry::Boolean { target, cutter, .. } => [Some(target.as_str()), Some(cutter.as_str())],
        Geometry::Pattern { seed, .. } => [Some(seed.as_str()), None],
        Geometry::Extrude { sketch, .. } => [Some(sketch.as_str()), None],
        Geometry::SolidExtrude { target, .. }
        | Geometry::SeamTreatment { target, .. }
        | Geometry::RimTreatment { target, .. }
        | Geometry::EdgeTreatment { target, .. }
        | Geometry::WallMove { target, .. }
        | Geometry::MoveFace { target, .. } => [Some(target.as_str()), None],
        _ => [None, None],
    };
    [a, b].into_iter().flatten()
}

fn read_bindings<'a>(
    outputs: Tokens<'a>,
    keys: [&str; 2],
    declarations: &mut BTreeSet<&'a str>,
) -> Result<[&'a str; 2], String> {
    let mut bindings = [None; 2];
    for binding in outputs.list("{", "}")? {
        let i = keys
            .iter()
            .position(|&key| key == binding.word(0))
            .ok_or_else(|| format!("Expected {} and {} output bindings", keys[0], keys[1]))?;
        let name = match binding.len() {
            1 => binding.ident(0),
            3 if binding.word(1) == ":" => binding.ident(2),
            _ => None,
        }
        .filter(|name| is_identifier(name))
        .ok_or("Expected a body binding")?;
        if bindings[i].replace(name).is_some() || !declarations.insert(name) {
            return Err(format!("Duplicate name {name}"));
        }
    }
    match bindings {
        [Some(first), Some(second)] => Ok([first, second]),
        _ => Err(format!("Bind both {} and {}", keys[0], keys[1])),
    }
}

fn is_identifier(s: &str) -> bool {
    !matches!(
        s,
        "const"
            | "let"
            | "var"
            | "true"
            | "false"
            | "function"
            | "class"
            | "new"
            | "return"
            | "import"
            | "export"
            | "null"
            | "undefined"
            | "PI"
    ) && !s.starts_with('$')
}

#[derive(Default)]
pub(super) struct ResolvedProfiles {
    pub slot_rims: BTreeMap<String, Vec<SlotRim>>,
    pub seam_cuts: BTreeMap<String, (Vec<StraightSeam>, f64)>,
    pub polygons: BTreeMap<String, String>,
    pub rectangles: BTreeMap<String, [f64; 4]>,
    pub wall_moves: BTreeMap<String, wall::Prism>,
    pub finished_caps: BTreeMap<String, String>,
    pub planar_rims: BTreeMap<String, String>,
    pub moved_faces: BTreeMap<String, String>,
}

impl Model {
    pub(super) fn lower_resolved(
        &self,
        source: &str,
        body: &str,
        profiles: &ResolvedProfiles,
    ) -> String {
        self.lower_scad(source, Some(body), profiles)
    }

    pub(super) fn parameter_source(&self, source: &str) -> String {
        self.parameters
            .iter()
            .map(|(name, span)| format!("{name} = {};\n", source[span.clone()].trim()))
            .collect()
    }

    pub fn treatment_suppression(&self, binding: &str) -> Option<bool> {
        self.treatment_ranges
            .get(binding)
            .map(|(full, inner)| full != inner)
    }

    pub fn treatment_toggle(&self, source: &str, binding: &str) -> Option<(Range<usize>, String)> {
        let (full, inner) = self.treatment_ranges.get(binding)?;
        let replacement = if full == inner {
            format!("suppress({})", &source[inner.clone()])
        } else {
            source[inner.clone()].to_owned()
        };
        Some((full.clone(), replacement))
    }

    pub fn removable_treatment(&self, binding: &str) -> Option<Range<usize>> {
        (self.treatment_ranges.contains_key(binding) && !self.is_referenced(binding)).then(|| {
            self.by_binding(binding)
                .expect("parsed treatment")
                .declaration
                .clone()
        })
    }

    /// Scalar bindings in declaration order, with ranges in the original model source.
    pub fn scalar_bindings(&self) -> impl Iterator<Item = (&str, Range<usize>)> {
        self.parameters
            .iter()
            .map(|(name, range)| (name.as_str(), range.clone()))
    }

    pub fn sketch(&self, id: &str) -> Option<&Sketch> {
        self.sketches.iter().find(|sketch| sketch.item.id == id)
    }

    pub fn feature(&self, id: &str) -> Option<&Feature> {
        self.bodies().find(|f| f.body.id == id)
    }

    pub fn bodies(&self) -> impl Iterator<Item = &Feature> {
        self.features.iter().filter(|f| self.is_current(f))
    }

    pub fn is_current(&self, feature: &Feature) -> bool {
        !self.consumed.contains(&feature.binding)
    }

    pub fn by_binding(&self, binding: &str) -> Option<&Feature> {
        self.features.iter().find(|f| f.binding == binding)
    }

    pub fn is_referenced(&self, binding: &str) -> bool {
        self.sketches.iter().any(|sketch| {
            sketch
                .attachment
                .as_ref()
                .is_some_and(|a| a.target == binding)
        }) || self
            .features
            .iter()
            .any(|f| inputs(f).any(|input| input == binding))
    }

    pub fn next_output_bindings(&self, pair: [&str; 2]) -> [String; 2] {
        self.output_bindings(pair).next().unwrap()
    }

    pub fn output_bindings<'a>(
        &'a self,
        pair: [&'a str; 2],
    ) -> impl Iterator<Item = [String; 2]> + 'a {
        (1..)
            .map(move |n| pair.map(|prefix| format!("{prefix}_{n}")))
            .filter(|names| {
                names.iter().all(|id| {
                    self.by_binding(id).is_none()
                        && !self.parameters.iter().any(|(param, _)| param == id)
                        && self.sketch(id).is_none()
                })
            })
    }

    pub fn next_body(&self) -> String {
        for n in 1.. {
            let id = format!("body_{n}");
            if !self
                .features
                .iter()
                .any(|f| f.binding == id || f.body.id == id)
                && !self.parameters.iter().any(|(param, _)| param == &id)
                && self.sketch(&id).is_none()
            {
                return id;
            }
        }
        unreachable!()
    }

    pub fn lower(&self, source: &str, body: Option<&str>) -> String {
        self.lower_scad(source, body, &ResolvedProfiles::default())
    }

    fn lower_scad(&self, source: &str, body: Option<&str>, profiles: &ResolvedProfiles) -> String {
        let mut lines = vec![String::new(); source.lines().count().max(1)];
        let mut emit = |offset, code: String| {
            lines[super::line(source, offset) - 1].push_str(&code);
        };
        for (name, value) in &self.parameters {
            emit(
                value.start,
                format!("{name} = {}; ", source[value.clone()].trim()),
            );
        }
        for sketch in &self.sketches {
            let name = &sketch.item.id;
            for (i, drawing) in sketch.drawings.iter().enumerate() {
                emit(
                    sketch.declaration.start,
                    format!(
                        "module scadence_profile_{name}_{i}() {{ {} }} ",
                        drawing.emit(source)
                    ),
                );
            }
        }
        for feature in &self.features {
            let code = match &feature.geometry {
                Geometry::EdgeTreatment { target, .. } | Geometry::SeamTreatment { target, .. } |
                Geometry::RimTreatment { target, .. } if self.treatment_suppression(&feature.binding) == Some(true) =>
                    format!("scadence_body_{target}();"),
                Geometry::Imported(mesh) => mesh.scad(),
                Geometry::Extrude {
                    sketch,
                    distance,
                    face,
                } => {
                    let plane = self.sketch(sketch).unwrap();
                    let [x, y, z] = plane.world_translation(self, source);
                    let transform = plane.basis([0.; 3]).scad_transform();
                    let profile =
                        self.profile_scad(sketch, &feature.binding, face.is_some(), profiles);
                    format!(
                        "translate([{x},{y},{z}]) {transform}linear_extrude(height = {}) {{ {profile} }} ",
                        source[distance.clone()].trim()
                    )
                }
                Geometry::SolidExtrude { sketch_backed: true, target, .. }
                    if self.by_binding(target).is_some_and(|body| body.uses_finished_cap(self)) =>
                {
                    profiles.finished_caps.get(&feature.binding).cloned().unwrap_or_else(||
                        "assert(false, \"The finished cap must be resolved from the current body\");".into())
                }
                Geometry::SolidExtrude {
                    sketch_backed: true,
                    ..
                } => box_face::resolved_extents(
                    self,
                    source,
                    &feature.binding,
                    Some(&profiles.rectangles),
                )
                .map_or_else(
                    || box_face::emit_cap(self, source, feature, profiles),
                    |extents| extents.emit(),
                ),
                Geometry::SolidExtrude {
                    sketch_backed: false,
                    ..
                } => box_face::extents(self, source, &feature.binding)
                    .expect("validated box face")
                    .emit(),
                Geometry::Cylinder { at, radius, height } => {
                    let [x, y, z] = at.each_ref().map(|r| &source[r.clone()]);
                    let r = &source[radius.clone()];
                    let h = &source[height.clone()];
                    format!(
                        "assert(({r})>0 && ({h})>0,\"Cylinder radius and height must be positive\") translate([{x},{y},{z}]) cylinder(h={h},r={r},$fn=32);"
                    )
                }
                Geometry::Box { at, size } => {
                    let [x, y, z] = at
                        .clone()
                        .map_or(["0"; 3], |v| v.map(|span| source[span].trim()));
                    let [w, d, h] = size.clone().map(|span| source[span].trim());
                    format!("translate([{x}, {y}, {z}]) cube([{w}, {d}, {h}]); ")
                }
                Geometry::MoveFace { .. } => profiles.moved_faces.get(&feature.binding).cloned().unwrap_or_else(||
                    "assert(false, \"Move Face needs a resolved body\");".into()),
                Geometry::WallMove { .. } => profiles
                    .wall_moves
                    .get(&feature.binding)
                    .map_or_else(String::new, wall::Prism::emit),
                Geometry::Split {
                    target,
                    plane,
                    positive,
                } => split::emit_split(self, source, target, plane, *positive, profiles),
                Geometry::Pattern { seed, axes } => pattern::emit_pattern(source, seed, axes),
                Geometry::EdgeTreatment {
                    kind,
                    target,
                    edges,
                    amount,
                } => edge_treatment::emit(self, source, target, edges, amount, *kind),
                Geometry::SeamTreatment { kind, target, .. } => {
                    profiles.seam_cuts.get(&feature.binding).map_or_else(
                        || format!("scadence_body_{target}();"),
                        |(seam, distance)| straight_seam::emit(target, seam, *distance, *kind),
                    )
                }
                Geometry::RimTreatment {
                    kind,
                    target,
                    amount,
                    openings,
                    planar,
                } => {
                    if planar.is_some() {
                        profiles.planar_rims.get(&feature.binding).cloned().unwrap_or_else(||
                            "assert(false, \"The planar rim must be resolved from the current body\");".into())
                    } else if !openings.is_empty() {
                        profiles.slot_rims.get(&feature.binding).map_or_else(
                            || format!("scadence_body_{target}();"),
                            |slots| {
                                rim::slots::emit_openings(
                                    target,
                                    &source[amount.clone()],
                                    *kind,
                                    slots,
                                )
                            },
                        )
                    } else {
                        rim::emit(self, source, target, amount, *kind)
                    }
                }
                Geometry::Boolean {
                    op,
                    target,
                    cutter,
                    removed,
                } => {
                    let op = op.scad(*removed);
                    format!("{op}() {{ scadence_body_{target}(); scadence_body_{cutter}(); }}")
                }
            };
            let binding = &feature.binding;
            let render = if body.map_or_else(|| self.is_current(feature), |id| id == binding) {
                format!(" scadence_body_{binding}();")
            } else {
                String::new()
            };
            emit(
                feature.declaration.start,
                format!("module scadence_body_{binding}() {{ {code} }}{render} "),
            );
        }
        lines.push(String::new());
        lines.join("\n")
    }

    fn profile_scad(
        &self,
        sketch: &str,
        binding: &str,
        linked: bool,
        profiles: &ResolvedProfiles,
    ) -> String {
        if linked {
            profiles.polygons.get(binding).cloned().unwrap_or_default()
        } else {
            let drawing = self.sketch(sketch).unwrap().single_profile().unwrap();
            format!("scadence_profile_{sketch}_{drawing}();")
        }
    }

    /// The replacement range and surrounding text for a new modeling statement.
    /// Older UI edits could leave code after view; move that view when adding the next statement.
    pub fn declaration_site(&self, source: &str) -> (Range<usize>, String, String) {
        let Some(view) = &self.view else {
            return (source.len()..source.len(), String::new(), String::new());
        };
        let statement = &view.declaration;
        let start = source[..statement.start].rfind('\n').map_or(0, |i| i + 1);
        let start = if source[start..statement.start].trim().is_empty() {
            start
        } else {
            statement.start
        };
        if statement.end < self.last_statement_end {
            return (
                start..source.len(),
                source[statement.end..].to_owned(),
                format!("\n{}\n", &source[start..statement.end]),
            );
        }
        let blank = start.checked_sub(1).map(|previous| {
            let line = source[..previous].rfind('\n').map_or(0, |i| i + 1);
            (line, source[line..previous].trim().is_empty())
        });
        if let Some((line, true)) = blank {
            (line..line, String::new(), String::new())
        } else {
            (start..start, String::new(), "\n".into())
        }
    }

    pub fn visibility_edit(&self, source: &str, id: &str) -> (Range<usize>, String) {
        View::visibility_edit(self.view.as_ref(), source, id)
    }

    pub fn name_edit(
        &self,
        source: &str,
        id: &str,
        name: &str,
    ) -> Result<(Range<usize>, String), String> {
        View::name_edit(self.view.as_ref(), source, id, name)
    }

    pub fn geometry_source<'a>(&self, source: &'a str) -> std::borrow::Cow<'a, str> {
        let Some(view) = &self.view else {
            return source.trim().into();
        };
        let before = source[..view.declaration.start].trim_end();
        let after = source[view.declaration.end..].trim_start();
        if after.is_empty() {
            return before.trim_start().into();
        }
        format!("{}\n{}", before.trim_start(), after.trim_end()).into()
    }

    pub fn studio_settings(&self) -> Option<&StudioSettings> {
        self.view.as_ref()?.studio.as_ref()
    }

    pub fn studio_material(&self, id: &str) -> Option<StudioMaterial> {
        self.view.as_ref()?.get(id)?.material
    }

    pub fn studio_edit(
        &self,
        source: &str,
        settings: &StudioSettings,
    ) -> Result<(Range<usize>, String), String> {
        View::studio_edit(self.view.as_ref(), source, settings)
    }

    pub fn studio_material_edit(
        &self,
        source: &str,
        id: &str,
        material: Option<StudioMaterial>,
    ) -> Result<(Range<usize>, String), String> {
        if !self.bodies().any(|feature| feature.body.id == id) {
            return Err("Studio materials need a finished solid".into());
        }
        View::material_edit(self.view.as_ref(), source, id, material)
    }

    pub fn deletion_edit(
        &self,
        source: &str,
        declaration: Range<usize>,
        id: &str,
    ) -> (Range<usize>, String) {
        let mut edits = vec![(declaration, String::new())];
        if let Some(edit) = self
            .view
            .as_ref()
            .and_then(|view| view.deletion_edit(source, id))
        {
            edits.push(edit);
        }
        edits.sort_by_key(|(span, _)| span.start);
        let range = edits.first().unwrap().0.start..edits.last().unwrap().0.end;
        let mut replacement = source[range.clone()].to_owned();
        for (span, value) in edits.into_iter().rev() {
            replacement.replace_range(span.start - range.start..span.end - range.start, &value);
        }
        (range, replacement)
    }
}

pub fn expression_edit(span: Range<usize>, value: &str) -> Result<(Range<usize>, String), String> {
    let value = value.trim();
    let tokens = lex(value).map_err(|e| e.to_string())?;
    let input = Tokens {
        source: value,
        items: &tokens,
    };
    input
        .validate(
            &tokens
                .iter()
                .filter_map(|t| match &t.token {
                    Token::Ident(_) => Some(&value[t.span.clone()]),
                    _ => None,
                })
                .collect(),
        )
        .map_err(str::to_owned)?;
    Ok((span, value.to_owned()))
}

type Options<'a> = BTreeMap<&'a str, Tokens<'a>>;

fn read_result(id: &str, opts: &Options<'_>, sequence: usize) -> Result<Item, &'static str> {
    if let Some(result) = opts.get("result") {
        let fields = result.options()?;
        if fields.len() != 1
            || fields
                .get("mode")
                .is_none_or(|mode| mode.text() != "\"new\"")
        {
            return Err("Only result: { mode: \"new\" } is supported");
        }
    }
    let number = id
        .strip_prefix("body_")
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(sequence);
    Ok(Item {
        id: id.into(),
        name: format!("Body {number:02}"),
        hidden: false,
    })
}

fn read_pair<'a>(opts: &Options<'a>, key: &str) -> Result<[Tokens<'a>; 2], &'static str> {
    read_vector(opts, key)
}

fn read_vector<'a, const N: usize>(
    opts: &Options<'a>,
    key: &str,
) -> Result<[Tokens<'a>; N], &'static str> {
    opts.get(key)
        .ok_or("Missing coordinates")?
        .list("[", "]")?
        .try_into()
        .map_err(|_| "Unexpected coordinate count")
}

#[derive(Clone, Copy)]
struct Tokens<'a> {
    source: &'a str,
    items: &'a [SpannedToken],
}

impl<'a> Tokens<'a> {
    fn len(self) -> usize {
        self.items.len()
    }
    fn slice(self, range: Range<usize>) -> Self {
        Self {
            items: self.items.get(range).unwrap_or_default(),
            ..self
        }
    }
    fn word(self, i: usize) -> &'a str {
        self.items
            .get(i)
            .map_or("", |t| &self.source[t.span.clone()])
    }
    fn ident(self, i: usize) -> Option<&'a str> {
        matches!(self.items.get(i)?.token, Token::Ident(_)).then(|| self.word(i))
    }
    fn span(self) -> Range<usize> {
        self.items.first().map_or(0, |t| t.span.start)..self.items.last().map_or(0, |t| t.span.end)
    }
    fn text(self) -> &'a str {
        &self.source[self.span()]
    }

    fn list(self, open: &str, close: &str) -> Result<Vec<Self>, &'static str> {
        if self.len() < 2 || self.word(0) != open || self.word(self.len() - 1) != close {
            return Err("Unbalanced or missing delimiters");
        }
        let mut parts = Vec::new();
        let mut nesting = Vec::new();
        let mut start = 1;
        for i in 1..self.len() - 1 {
            match self.word(i) {
                "(" => nesting.push(")"),
                "[" => nesting.push("]"),
                "{" => nesting.push("}"),
                delimiter @ (")" | "]" | "}") => {
                    if nesting.pop() != Some(delimiter) {
                        return Err("Unbalanced delimiters");
                    }
                }
                "," if nesting.is_empty() => {
                    if start == i {
                        return Err("Missing value");
                    }
                    parts.push(self.slice(start..i));
                    start = i + 1;
                }
                _ => {}
            }
        }
        if !nesting.is_empty() {
            return Err("Unclosed expression");
        }
        if start < self.len() - 1 {
            parts.push(self.slice(start..self.len() - 1));
        }
        Ok(parts)
    }

    fn extrusion(self) -> Result<(Self, Self), &'static str> {
        let form = "Expected extrude(sketch, { distance, result })";
        let args = self.slice(1..self.len()).list("(", ")")?;
        let [sketch, options] = args.as_slice() else {
            return Err(form);
        };
        Ok((*sketch, *options))
    }

    fn options(self) -> Result<Options<'a>, &'static str> {
        let mut opts = BTreeMap::new();
        for part in self.list("{", "}")? {
            let name = part.ident(0).ok_or("Expected a property name")?;
            if part.word(1) != ":" || part.len() < 3 {
                return Err("Expected a property value");
            }
            if opts.insert(name, part.slice(2..part.len())).is_some() {
                return Err("Duplicate property");
            }
        }
        Ok(opts)
    }

    fn validate(self, variables: &BTreeSet<&str>) -> Result<(), &'static str> {
        for (i, token) in self.items.iter().enumerate() {
            match token.token {
                Token::Ident(_) if variables.contains(self.word(i)) => {}
                Token::Ident(_) => return Err("Unknown numeric parameter"),
                Token::Number(n) if n.is_finite() => {}
                Token::LParen
                | Token::RParen
                | Token::Plus
                | Token::Minus
                | Token::Star
                | Token::Slash
                | Token::Percent => {}
                _ => return Err("Expected a numeric expression (+, -, *, /, %)"),
            }
        }
        let value = self.text();
        if value.contains(['\n', '\r'])
            || ["++", "--", "//", "/*"].iter().any(|op| value.contains(op))
            || numeric::parse(self.items, |name| variables.contains(name).then_some(1.)).is_none()
        {
            return Err("Expected a single numeric expression");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../../../examples/visual-plate.scadence");

    #[test]
    fn edits_and_lowers_without_losing_source_or_geometry() {
        let mut source = EXAMPLE.to_owned();
        let model = read(&source).unwrap();
        let (span, value) = model
            .name_edit(&source, "body_1", "Test \"plate\"")
            .unwrap();
        source.replace_range(span, &value);
        let model = read(&source).unwrap();
        let Drawing::Rectangle {
            fields: [_, _, width, _],
            ..
        } = &model.sketches[0].drawings[0]
        else {
            panic!("expected rectangle");
        };
        let width = width.clone();
        let (span, value) = expression_edit(width, "20 * 2").unwrap();
        source.replace_range(span, &value);
        let source = source.replace("const height = 20;", "const height = 30;");
        let model = read(&source).unwrap();
        let lower = model.lower(&source, None);
        assert_eq!(lower.lines().count(), source.lines().count());
        let feature = model.feature("body_1").unwrap();
        assert_eq!(feature.body.name, "Test \"plate\"");
        assert_eq!(feature.body.id, "body_1");
        let Geometry::Extrude { distance, .. } = &feature.geometry else {
            panic!("expected extrusion")
        };
        assert_eq!(&source[distance.clone()], "height / 2");
        let rendered = crate::render_model(&source, None).result.unwrap();
        let expected = crate::render_buffer("translate([2,3,0]) cube([40,30,15]);", None).unwrap();
        let bounds = |mesh: &scadence_viewport::Mesh| -> [_; 3] {
            std::array::from_fn(|i| {
                mesh.positions
                    .iter()
                    .map(|p| p[i])
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                        (lo.min(p), hi.max(p))
                    })
            })
        };
        assert_eq!(bounds(&rendered.mesh), bounds(&expected.mesh));
        assert_eq!(rendered.mesh.triangle_count(), 12);
        assert!(
            rendered.outline[0]
                .contours
                .iter()
                .any(|line| line.contains(&[42.0, 33.0, 0.0]))
        );
    }

    #[test]
    fn rejects_bad_references_and_legacy_source() {
        assert!(
            read(&EXAMPLE.replace("extrude(sketch_1,", "extrude(missing,"))
                .unwrap_err()
                .contains("Unknown sketch missing")
        );
        assert!(read("// scadence:1\nheight = 20;\n").is_err());
        assert!(read(&EXAMPLE.replace("height / 2", "height ^ 2")).is_err());
        assert!(expression_edit(0..0, "1); cube(4); (").is_err());
        assert!(
            crate::render_model(&EXAMPLE.replace("height / 2", "("), None)
                .result
                .is_err()
        );
    }

    #[test]
    fn rejects_old_action_metadata_and_receiver_syntax() {
        assert!(read(&EXAMPLE.replace("extrude(sketch_1, {", "sketch_1.extrude({")).is_err());
        assert!(read(&EXAMPLE.replace("distance: height", "height: height")).is_err());
        assert!(read(&EXAMPLE.replace("mode: \"new\"", "mode: \"new\", name: \"Plate\"")).is_err());
        let geometry = EXAMPLE.split("view(").next().unwrap();
        assert!(read(&format!("{geometry}view({{ hidden: [body_1] }});")).is_err());
    }

    #[test]
    fn updates_names_and_visibility_without_touching_action_source() {
        let geometry = EXAMPLE.split("view(").next().unwrap();
        let mut source = geometry.to_owned();
        let model = read(&source).unwrap();
        assert_eq!(model.feature("body_1").unwrap().body.name, "Body 01");
        let (span, value) = model.name_edit(&source, "body_1", "Renamed").unwrap();
        source.replace_range(span, &value);
        let (span, value) = read(&source).unwrap().visibility_edit(&source, "body_1");
        source.replace_range(span, &value);
        assert!(source.starts_with(geometry));
        let model = read(&source).unwrap();
        let body = model.feature("body_1").unwrap();
        assert_eq!(body.body.name, "Renamed");
        assert!(body.body.hidden);
        let (span, value) = model.deletion_edit(&source, body.declaration.clone(), "body_1");
        source.replace_range(span, &value);
        let model = read(&source).unwrap();
        assert!(model.features.is_empty() && model.view.as_ref().unwrap().get("body_1").is_none());
    }

    #[test]
    fn box_and_plate_render_as_distinct_bodies() {
        let source = include_str!("../../../examples/plate-and-fixture.scadence");
        let model = read(source).unwrap();
        assert_eq!(model.features.len(), 2);
        let rendered = crate::render_model(source, None).result.unwrap();
        assert_eq!(rendered.mesh.triangle_count(), 24);
        assert_eq!(rendered.bodies[0].0, "body_1");
        assert_eq!(rendered.bodies[1].0, "fixture");
        assert!(rendered.bodies[0].1.positions.iter().all(|p| p[0] <= 60.0));
        assert!(rendered.bodies[1].1.positions.iter().all(|p| p[0] >= 68.0));
        let (span, value) = model
            .name_edit(source, "fixture", "Cutting fixture")
            .unwrap();
        let mut edited = source.to_owned();
        edited.replace_range(span, &value);
        let model = read(&edited).unwrap();
        let (span, value) = model.visibility_edit(&edited, "fixture");
        edited.replace_range(span, &value);
        let reopened = read(&edited).unwrap();
        assert_eq!(
            reopened.feature("fixture").unwrap().body.name,
            "Cutting fixture"
        );
        assert!(reopened.feature("fixture").unwrap().body.hidden);
        assert!(!reopened.feature("body_1").unwrap().body.hidden);
        assert_eq!(
            crate::render_model(&edited, None).result.unwrap().bodies,
            rendered.bodies
        );
    }

    #[test]
    fn authored_declarations_go_before_view_even_in_older_files() {
        let view = "view({ items: { plate: { name: \"Plate\" } } });";
        let initial = "// scadence-model:1\nconst plate = box({ size: [10, 10, 3] });";
        let feature = "const extra = box({ at: [20, 0, 0], size: [2, 2, 2] });";
        for mut source in [
            format!("{initial}\n\n{view}\n"),
            format!(
                "// scadence-model:1\n{view}\n{}",
                &initial[HEADER.len() + 1..]
            ),
        ] {
            let model = read(&source).unwrap();
            let (range, before, after) = model.declaration_site(&source);
            source.replace_range(range, &format!("{before}\n{feature}\n{after}"));
            assert!(source.find("const plate").unwrap() < source.find(feature).unwrap());
            assert!(source.trim_end().ends_with(view));
            let model = read(&source).unwrap();
            assert!(model.feature("extra").is_some());
        }
    }

    #[test]
    fn rename_inserts_multiline_items_without_displacing_comments_or_commas() {
        for comma in ["", ","] {
            let mut source = format!(
                "// scadence-model:1\nconst plate = box({{ size: [10, 10, 3] }});\nconst extra = box({{ size: [2, 2, 2] }});\n\nview({{\n    items: {{\n        plate: {{ name: \"Plate\" }}{comma} // keep this\n    }}\n}});\n"
            );
            let (range, replacement) = read(&source)
                .unwrap()
                .name_edit(&source, "extra", "Teste")
                .unwrap();
            source.replace_range(range, &replacement);
            assert!(source.contains(&format!("plate: {{ name: \"Plate\" }}, // keep this\n        extra: {{ name: \"Teste\" }}{comma}\n    }}")));
            assert_eq!(
                read(&source).unwrap().feature("extra").unwrap().body.name,
                "Teste"
            );
        }
    }

    #[test]
    fn visibility_round_trips_without_changing_geometry() {
        let mut source = EXAMPLE.to_owned();
        let model = read(&source).unwrap();
        let (span, value) = model.visibility_edit(&source, "body_1");
        source.replace_range(span, &value);
        let model = read(&source).unwrap();
        assert!(!model.sketches[0].item.hidden);
        assert!(model.feature("body_1").unwrap().body.hidden);
        let normal = crate::render_model(EXAMPLE, None).result.unwrap();
        let hidden = crate::render_model(&source, None).result.unwrap();
        assert_eq!(normal.mesh, hidden.mesh);
        assert_eq!(normal.outline, hidden.outline);
        let (span, value) = model.visibility_edit(&source, "body_1");
        source.replace_range(span, &value);
        let reopened = read(&source).unwrap();
        let body = &reopened.feature("body_1").unwrap().body;
        assert!(!body.hidden);
        assert_eq!(body.name, "Base plate");
        assert!(!source.contains("visible:"));
    }

    #[test]
    fn showing_an_unnamed_item_removes_its_empty_view_record() {
        let mut source = EXAMPLE.split("view(").next().unwrap().to_owned();
        let (span, value) = read(&source).unwrap().visibility_edit(&source, "body_1");
        source.replace_range(span, &value);
        assert!(source.contains("body_1: { visible: false }"));
        let (span, value) = read(&source).unwrap().visibility_edit(&source, "body_1");
        source.replace_range(span, &value);
        let reopened = read(&source).unwrap();
        assert!(reopened.view.as_ref().unwrap().get("body_1").is_none());
        assert!(!reopened.feature("body_1").unwrap().body.hidden);
    }
}
