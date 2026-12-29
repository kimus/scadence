//! Source-level relations resolved to bounded sketch-local solver inputs.
#[cfg(test)]
mod tests;
use super::{Drawing, LineEnd, Sketch, Tokens, is_identifier};
use sketch_solver::{
    Along, Constraint, EntityId, Pair, Sketch as Solver, SolveOptions, Source, Status,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Fixed,
    Coincident,
    Horizontal,
    Vertical,
    Parallel,
    Perpendicular,
    Concentric,
    Equal,
    Tangent,
    Length,
    OffsetX,
    OffsetY,
    Radius,
}

impl Kind {
    pub const ALL: [Self; 13] = [
        Self::Fixed,
        Self::Coincident,
        Self::Horizontal,
        Self::Vertical,
        Self::Parallel,
        Self::Perpendicular,
        Self::Concentric,
        Self::Equal,
        Self::Tangent,
        Self::Length,
        Self::OffsetX,
        Self::OffsetY,
        Self::Radius,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Coincident => "coincident",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Parallel => "parallel",
            Self::Perpendicular => "perpendicular",
            Self::Concentric => "concentric",
            Self::Equal => "equal",
            Self::Tangent => "tangent",
            Self::Length => "length",
            Self::OffsetX => "offsetX",
            Self::OffsetY => "offsetY",
            Self::Radius => "radius",
        }
    }

    pub fn dimension(self) -> bool {
        matches!(
            self,
            Self::Length | Self::OffsetX | Self::OffsetY | Self::Radius
        )
    }
}

#[derive(Debug)]
pub struct Relation {
    pub id: String,
    pub kind: Kind,
    pub refs: Vec<String>,
    pub value: Option<Range<usize>>,
    pub at: Option<[Range<usize>; 2]>,
    pub span: Range<usize>,
}

pub(super) fn read(input: Tokens<'_>, variables: &BTreeSet<&str>) -> Result<Vec<Relation>, String> {
    let mut relations = Vec::new();
    for (id, expr) in input.options()? {
        if !is_identifier(id) {
            return Err("Invalid constraint ID".into());
        }
        let kind = Kind::ALL
            .into_iter()
            .find(|k| k.name() == expr.word(0))
            .ok_or_else(|| format!("Unknown sketch constraint {id}"))?;
        let opts = super::sketch::options(expr)?;
        if opts.keys().any(|key| {
            !matches!(*key, "refs" | "value" | "at") || (*key == "at" && kind != Kind::Fixed)
        }) {
            return Err(format!("Constraint {id} has an unknown property"));
        }
        let refs = opts
            .get("refs")
            .ok_or("Missing constraint refs")?
            .list("[", "]")?
            .into_iter()
            .map(|t| {
                serde_json::from_str::<String>(t.text())
                    .map_err(|_| format!("Constraint {id} references must be quoted"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let value = opts.get("value").copied();
        if kind.dimension() != value.is_some() {
            return Err(format!("Invalid dimension value for {id}"));
        }
        if let Some(value) = value {
            value.validate(variables)?;
        }
        let at = if opts.contains_key("at") {
            let at = super::read_pair(&opts, "at")?;
            for field in at {
                field.validate(variables)?;
            }
            Some(at.map(Tokens::span))
        } else {
            None
        };
        relations.push(Relation {
            at,
            id: id.into(),
            kind,
            refs,
            value: value.map(Tokens::span),
            span: expr.span(),
        });
    }
    relations.sort_by_key(|r| r.span.start);
    Ok(relations)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Point,
    Line,
    Circle,
    Arc,
}

impl Operand {
    fn curved(self) -> bool {
        matches!(self, Self::Circle | Self::Arc)
    }
}

pub fn operands(model: &Sketch) -> Vec<(String, Operand)> {
    let mut operands = Vec::new();
    for (key, drawing) in model.keys.iter().zip(&model.drawings) {
        let (kind, points): (_, &[&str]) = match drawing {
            Drawing::Line {
                ends: [LineEnd::Point(_), LineEnd::Point(_)],
                ..
            } => (Operand::Line, &["from", "to"]),
            Drawing::Circle { .. } => (Operand::Circle, &["center"]),
            Drawing::Arc { .. } => (Operand::Arc, &["center", "from", "to"]),
            _ => continue,
        };
        operands.push((key.clone(), kind));
        operands.extend(
            points
                .iter()
                .map(|role| (format!("{key}.{role}"), Operand::Point)),
        );
    }
    operands
}

pub fn applicable(kind: Kind, operands: &[Operand]) -> bool {
    use Kind::*;
    use Operand::*;
    match (kind, operands) {
        (Fixed, [Point]) | (Coincident | OffsetX | OffsetY, [Point, Point]) => true,
        (Horizontal | Vertical, [Line] | [Point, Point]) => true,
        (Parallel | Perpendicular | Equal, [Line, Line]) | (Length, [Line]) => true,
        (Concentric | Equal, [a, b]) => a.curved() && b.curved(),
        (Tangent, [Line, Arc] | [Arc, Line]) => true,
        (Radius, [a]) => a.curved(),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub degrees_of_freedom: usize,
    pub redundant: Vec<String>,
}

#[derive(Default)]
pub(super) struct Solved {
    pub points: BTreeMap<String, [f64; 2]>,
    pub radii: BTreeMap<String, f64>,
    pub report: Option<Report>,
}

pub(super) fn solve(
    model: &Sketch,
    source: &str,
    evaluate: &mut impl FnMut(&[&str]) -> Result<Vec<f64>, String>,
) -> Result<Solved, String> {
    if model.constraints.is_empty() {
        return Ok(Solved::default());
    }
    let mut solver = Solver::new();
    let mut entities = BTreeMap::new();
    let map_error = |e: sketch_solver::ModelError| format!("{e:?}");
    let mut values = |ranges: &[Range<usize>]| {
        evaluate(
            &ranges
                .iter()
                .map(|r| source[r.clone()].trim())
                .collect::<Vec<_>>(),
        )
    };
    for (key, drawing) in model.keys.iter().zip(&model.drawings) {
        let mut point =
            |solver: &mut Solver, role: &str, p: [f64; 2]| -> Result<EntityId, String> {
                let id = solver.point(Some(p)).map_err(map_error)?;
                entities.insert(format!("{key}.{role}"), (id, Operand::Point));
                Ok(id)
            };
        let entity = match drawing {
            Drawing::Line {
                ends: [LineEnd::Point(a), LineEnd::Point(b)],
                ..
            } => {
                let a = point(
                    &mut solver,
                    "from",
                    values(a)?.try_into().map_err(|_| "Invalid point")?,
                )?;
                let b = point(
                    &mut solver,
                    "to",
                    values(b)?.try_into().map_err(|_| "Invalid point")?,
                )?;
                (solver.line(a, b).map_err(map_error)?, Operand::Line)
            }
            Drawing::Circle { fields } => {
                let [x, y, r] = values(fields)?.try_into().map_err(|_| "Invalid circle")?;
                if r <= 0. {
                    return Err(format!("{key} needs a positive seed radius"));
                }
                let center = point(&mut solver, "center", [x, y])?;
                (
                    solver.circle(center, Some(r)).map_err(map_error)?,
                    Operand::Circle,
                )
            }
            Drawing::Arc { fields, clockwise } => {
                let [x, y, ax, ay, bx, by] =
                    values(fields)?.try_into().map_err(|_| "Invalid arc")?;
                let c = point(&mut solver, "center", [x, y])?;
                let a = point(&mut solver, "from", [ax, ay])?;
                let b = point(&mut solver, "to", [bx, by])?;
                (
                    solver.arc(c, a, b, *clockwise).map_err(map_error)?,
                    Operand::Arc,
                )
            }
            _ => continue,
        };
        entities.insert(key.clone(), entity);
    }
    let mut names = BTreeMap::new();
    for r in &model.constraints {
        let failure = |why: &str| format!("Constraint {}: {why}", r.id);
        let refs = r
            .refs
            .iter()
            .map(|key| {
                entities.get(key).copied().ok_or_else(|| {
                    failure(&format!("unknown or unsupported sketch reference {key}"))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !applicable(
            r.kind,
            &refs.iter().map(|(_, kind)| *kind).collect::<Vec<_>>(),
        ) {
            return Err(failure("unsupported operand combination"));
        }
        let value = if let Some(span) = &r.value {
            let [value] = values(std::slice::from_ref(span))?
                .try_into()
                .map_err(|_| failure("invalid dimension"))?;
            value
        } else {
            0.
        };
        let a = refs[0].0;
        let b = || refs[1].0;
        let pair = || {
            if refs.len() == 1 {
                Pair::Line(a)
            } else {
                Pair::Points(a, b())
            }
        };
        use Kind::*;
        let c = match r.kind {
            Fixed => Constraint::Fix {
                entity: a,
                at: r
                    .at
                    .as_ref()
                    .map(|fields| {
                        values(fields)?
                            .try_into()
                            .map_err(|_| failure("invalid fixed point"))
                    })
                    .transpose()?,
            },
            Coincident => Constraint::Coincident(a, b()),
            Horizontal => Constraint::Horizontal(pair()),
            Vertical => Constraint::Vertical(pair()),
            Parallel => Constraint::Parallel(a, b()),
            Perpendicular => Constraint::Perpendicular(a, b()),
            Concentric => Constraint::Coincident(
                entities[&format!("{}.center", r.refs[0])].0,
                entities[&format!("{}.center", r.refs[1])].0,
            ),
            Equal => Constraint::Equal(a, b()),
            Tangent => Constraint::Tangent(a, b()),
            Length => Constraint::Length { line: a, value },
            OffsetX | OffsetY => Constraint::Distance {
                a,
                b: b(),
                value,
                along: if r.kind == OffsetX {
                    Along::X
                } else {
                    Along::Y
                },
            },
            Radius => Constraint::Radius { curve: a, value },
        };
        let id = solver.add(c).map_err(|e| failure(&map_error(e)))?;
        names.insert(id.index(), r.id.as_str());
    }
    let solution = solver
        .solve_with(&SolveOptions {
            max_unknowns: 192,
            ..Default::default()
        })
        .map_err(|err| format!("Sketch solver: {err:?}"))?;
    let name = |source| match source {
        Source::Constraint(id) => names[&id.index()].to_owned(),
        Source::Arc(_) => "arc geometry".into(),
    };
    if solution.status != Status::Solved || !solution.conflicts.is_empty() {
        let ids = solution
            .conflicts
            .iter()
            .flat_map(|d| std::iter::once(d.source).chain(d.with.iter().copied()))
            .chain(solution.unmet.iter().map(|(src, _)| *src))
            .map(name)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(", ");
        return Err(if ids.is_empty() {
            "Sketch constraints did not solve".into()
        } else {
            format!("Sketch constraints did not solve: {ids}")
        });
    }
    if !solution.flipped.is_empty() {
        return Err("Sketch solve would flip an arc or tangent side".into());
    }
    let points = entities
        .iter()
        .filter_map(|(key, (id, _))| solution.point(*id).map(|p| (key.clone(), p)))
        .collect();
    let radii = entities
        .iter()
        .filter_map(|(key, (id, _))| solution.radius(*id).map(|r| (key.clone(), r)))
        .collect();
    Ok(Solved {
        points,
        radii,
        report: Some(Report {
            degrees_of_freedom: solution.dof,
            redundant: solution
                .redundant
                .iter()
                .map(|d| name(d.source))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        }),
    })
}
