#![forbid(unsafe_code)]

pub mod model;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use openrscad_eval::{FileResolver, LoadedFile, NullResolver};
use openrscad_geom::{GeomCache, ManifoldKernel};
pub use openrscad_syntax::customizer::{Control, Param, ParamValue};
use openrscad_syntax::{Expr, Stmt};
use scadence_viewport::Mesh;

const EVALUATION_BUDGET: u64 = 10_000_000;

#[derive(Debug)]
pub struct Rendered {
    pub mesh: Mesh,
    pub diagnostics: String,
    pub outline: Vec<SketchOutline>,
    pub step_issues: BTreeMap<String, StepIssue>,
    pub bodies: Vec<(String, Mesh)>,
}

/// Renders a saved SCAD file in-process; callers should run this off the UI thread.
pub fn render_file(path: &Path) -> Result<Rendered, String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    render_buffer(&source, Some(&path))
}

/// Renders the provided text, resolving includes and imports relative to its file, if any.
pub fn render_buffer(source: &str, path: Option<&Path>) -> Result<Rendered, String> {
    render_with_parameters(source, path, &[])
}

pub fn parameters(source: &str) -> Option<Vec<Param>> {
    let program = openrscad_syntax::parse(source).ok()?;
    Some(
        openrscad_syntax::customizer::extract(source)
            .params
            .into_iter()
            .filter(|param| {
                program.iter().any(
                    |stmt| matches!(&stmt.node, Stmt::Assign { name, .. } if name == &param.name),
                )
            })
            .collect(),
    )
}

pub fn render_with_parameters(
    source: &str,
    path: Option<&Path>,
    overrides: &[(String, ParamValue)],
) -> Result<Rendered, String> {
    render_tracked(source, path, overrides).result
}

pub struct TrackedRender {
    pub result: Result<Rendered, String>,
    pub dependencies: BTreeSet<PathBuf>,
}

/// Record resolver lookups even when evaluation fails or a referenced file is missing.
pub fn render_tracked(
    source: &str,
    path: Option<&Path>,
    overrides: &[(String, ParamValue)],
) -> TrackedRender {
    tracked(path, |resolver, directory| {
        render(source, resolver, directory, overrides)
    })
}

pub fn render_model(source: &str, path: Option<&Path>) -> TrackedRender {
    tracked(path, |resolver, directory| {
        let model = model::read(source)?;
        let mut solid = Rendered {
            mesh: Mesh::default(),
            diagnostics: String::new(),
            outline: Vec::new(),
            bodies: Vec::new(),
            step_issues: BTreeMap::new(),
        };
        let parameters = model.parameter_source(source);
        let mut rectangular_sketches = BTreeMap::new();
        for sketch in &model.sketches {
            let evaluated = model::face::geometry(sketch, source, |fields| {
                sketch_values(&parameters, fields, resolver, directory)
            })?;
            let [x, y, z] = evaluated.origin;
            if let Some((true, path)) = sketch
                .single_profile()
                .and_then(|i| evaluated.outlines.get(i))
                && let Some(bounds) = model::face::rectangle_bounds(path, [x, y])
            {
                rectangular_sketches.insert(sketch.item.id.as_str(), bounds);
            }
            let mut outline = SketchOutline {
                id: sketch.item.id.clone(),
                origin: [x, y, z],
                contours: vec![],
                open_lines: vec![],
                topology: None,
                topology_error: None,
            };
            for (closed, path) in evaluated.outlines {
                let line = path
                    .into_iter()
                    .map(|[a, b]| [(x + a) as f32, (y + b) as f32, z as f32])
                    .collect();
                if closed {
                    outline.contours.push(line);
                } else {
                    outline.open_lines.push(line);
                }
            }
            match evaluated.topology {
                Ok(topology) => outline.topology = Some(topology),
                Err(message) => outline.topology_error = Some(message),
            }
            solid.outline.push(outline);
        }
        let mut profiles = model::ResolvedProfiles::default();
        let sketch_face_targets: BTreeSet<_> = model
            .features
            .iter()
            .filter_map(|feature| match &feature.geometry {
                model::Geometry::SolidExtrude {
                    target,
                    sketch_backed: true,
                    ..
                } => Some(target.as_str()),
                _ => None,
            })
            .collect();
        let mut disconnected = BTreeSet::new();
        let mut rectangular_bodies = BTreeSet::new();
        for feature in &model.features {
            if model::inputs(feature).any(|binding| solid.step_issues.contains_key(binding)) {
                solid.step_issues.insert(
                    feature.binding.clone(),
                    StepIssue {
                        blocked: true,
                        message: "Blocked by an earlier feature".into(),
                    },
                );
                continue;
            }
            if let model::Geometry::SolidExtrude {
                target,
                face,
                sketch_backed: true,
                ..
            } = &feature.geometry
            {
                let rectangular = rectangular_bodies.contains(target.as_str());
                let error = if disconnected.contains(target.as_str()) {
                    Some("Cap Extrude needs one connected sketch region")
                } else if !rectangular
                    && !matches!(face, model::BoxFace::Top | model::BoxFace::Bottom)
                {
                    Some("Side-face Extrude needs a rectangular sketch profile")
                } else {
                    None
                };
                if let Some(message) = error {
                    solid.step_issues.insert(
                        feature.binding.clone(),
                        StepIssue {
                            blocked: false,
                            message: message.into(),
                        },
                    );
                    continue;
                }
                if rectangular {
                    rectangular_bodies.insert(feature.binding.as_str());
                }
            }
            if let model::Geometry::Extrude { sketch, face, .. } = &feature.geometry {
                let needed = sketch_face_targets.contains(feature.binding.as_str());
                let rectangle = if let Some((_, paths)) = face {
                    let outline = solid
                        .outline
                        .iter()
                        .find(|outline| &outline.id == sketch)
                        .expect("parsed sketch");
                    let resolved = outline
                        .topology
                        .as_ref()
                        .ok_or_else(|| {
                            outline
                                .topology_error
                                .clone()
                                .unwrap_or_else(|| "No selectable faces".into())
                        })
                        .and_then(|topology| topology.resolve(paths));
                    let paths = match resolved {
                        Ok(paths) => paths,
                        Err(message) => {
                            solid.step_issues.insert(
                                feature.binding.clone(),
                                StepIssue {
                                    blocked: false,
                                    message,
                                },
                            );
                            continue;
                        }
                    };
                    if needed && !model::face::one_connected_profile(&paths) {
                        disconnected.insert(feature.binding.as_str());
                    }
                    profiles
                        .polygons
                        .insert(feature.binding.clone(), model::face::polygon(&paths));
                    if let [path] = paths.as_slice() {
                        model::face::rectangle_bounds(path, [outline.origin[0], outline.origin[1]])
                    } else {
                        None
                    }
                } else {
                    rectangular_sketches.get(sketch.as_str()).copied()
                };
                if needed && let Some(bounds) = rectangle {
                    profiles.rectangles.insert(feature.binding.clone(), bounds);
                    rectangular_bodies.insert(feature.binding.as_str());
                }
            }
            if let model::Geometry::EdgeTreatment {
                kind,
                target,
                edges,
                amount,
            } = &feature.geometry
            {
                let [x, y, z] = model::edge_treatment::size(&model, source, target);
                let fields = [x.as_str(), y.as_str(), z.as_str(), &source[amount.clone()]];
                let fits =
                    sketch_values(&parameters, &fields, resolver, directory).is_ok_and(|values| {
                        let [x, y, z, distance] = values[..] else {
                            return false;
                        };
                        edges.iter().all(|edge| edge.fits(distance, [x, y, z]))
                    });
                if !fits {
                    solid.step_issues.insert(
                        feature.binding.clone(),
                        StepIssue {
                            blocked: false,
                            message: format!(
                                "{} [{}]: {}",
                                kind.label(),
                                feature.binding,
                                kind.limit_message()
                            ),
                        },
                    );
                    continue;
                }
            }
            let split = matches!(feature.geometry, model::Geometry::Split { .. });
            let kept = match feature.geometry {
                model::Geometry::Boolean {
                    op, removed: false, ..
                } => Some(op),
                _ => None,
            };
            if !split && kept.is_none() && !model.is_current(feature) {
                continue;
            }
            let result = render(
                &model.lower_resolved(source, &feature.binding, &profiles),
                resolver,
                directory,
                &[],
            )
            .map_err(|error| format!("{} · {}: {error}", feature.operation(), feature.body.name))?;
            if split && result.mesh.is_empty() {
                return Err(format!(
                    "Split [{}]: the cutting plane no longer crosses the target body.",
                    feature.binding
                ));
            }
            if let Some(op) = kept
                && result.mesh.is_empty()
            {
                let reason = match op {
                    model::SolidOperation::Subtract => "the cutter removes the entire target body",
                    model::SolidOperation::Intersect => "the bodies do not overlap",
                };
                return Err(format!("{} [{}]: {reason}.", op.label(), feature.binding));
            }
            if !model.is_current(feature) {
                continue;
            }
            if result.mesh.is_empty()
                && let model::Geometry::Boolean {
                    op, removed: true, ..
                } = feature.geometry
            {
                if !solid.diagnostics.is_empty() {
                    solid.diagnostics.push('\n');
                }
                solid.diagnostics.push_str(match op {
                    model::SolidOperation::Subtract => {
                        "Subtract: the cutter does not overlap the target; no removed piece."
                    }
                    model::SolidOperation::Intersect => {
                        "Intersect: the cutter covers the target; no removed piece."
                    }
                });
            }
            if solid.mesh.triangle_count() + result.mesh.triangle_count() > 1_000_000 {
                return Err("The model exceeds the preview triangle limit.".into());
            }
            let base = solid.mesh.positions.len() as u32;
            solid.mesh.positions.extend(&result.mesh.positions);
            solid.mesh.normals.extend(&result.mesh.normals);
            solid
                .mesh
                .indices
                .extend(result.mesh.indices.iter().map(|index| base + index));
            if !result.diagnostics.is_empty() {
                if !solid.diagnostics.is_empty() {
                    solid.diagnostics.push('\n');
                }
                solid.diagnostics.push_str(&result.diagnostics);
            }
            if !result.mesh.indices.is_empty() {
                solid.bodies.push((feature.body.id.clone(), result.mesh));
            }
        }
        Ok(solid)
    })
}

#[derive(Debug, PartialEq)]
pub struct SketchOutline {
    pub id: String,
    pub origin: [f64; 3],
    pub contours: Vec<Vec<[f32; 3]>>,
    pub open_lines: Vec<Vec<[f32; 3]>>,
    pub topology: Option<model::face::Topology>,
    pub topology_error: Option<String>,
}

#[derive(Debug)]
pub struct StepIssue {
    pub blocked: bool,
    pub message: String,
}

// Read full-precision values from evaluator IR. OpenSCAD echo truncates to six digits,
// which can move an otherwise connected junction off its curve.
fn sketch_values(
    parameters: &str,
    fields: &[&str],
    resolver: &dyn FileResolver,
    directory: &str,
) -> Result<Vec<f64>, String> {
    use openrscad_ir::Node;
    fn collect(node: &Node, numbers: &mut Vec<f64>) -> Option<()> {
        match node {
            Node::Provenance { child, .. } => collect(child, numbers),
            Node::Group(children) => children
                .iter()
                .try_for_each(|child| collect(child, numbers)),
            Node::Translate { v, .. } if v.iter().all(|n| n.is_finite()) => {
                numbers.extend(v);
                Some(())
            }
            _ => None,
        }
    }
    use std::fmt::Write as _;
    let mut code = parameters.to_owned();
    for group in fields.chunks(3) {
        let mut v = ["0"; 3];
        v[..group.len()].copy_from_slice(group);
        let [x, y, z] = v;
        write!(code, "translate([{x},{y},{z}]) square(1);").unwrap();
    }
    let output = evaluate(&code, resolver, directory, &[])?;
    let mut numbers = Vec::new();
    if collect(&output.node, &mut numbers).is_none()
        || numbers.len() != fields.len().div_ceil(3) * 3
    {
        return Err("Sketch coordinates and dimensions must be finite numbers".into());
    }
    numbers.truncate(fields.len());
    Ok(numbers)
}

fn tracked(
    path: Option<&Path>,
    work: impl FnOnce(&dyn FileResolver, &str) -> Result<Rendered, String>,
) -> TrackedRender {
    let files = DiskFiles::default();
    let result = (|| {
        if let Some(path) = path {
            let path = std::path::absolute(path).map_err(|e| e.to_string())?;
            let directory = path
                .parent()
                .and_then(Path::to_str)
                .ok_or("The SCAD directory is not valid UTF-8.")?;
            work(&files, directory)
        } else {
            work(&NullResolver, "")
        }
    })();
    TrackedRender {
        result,
        dependencies: files.dependencies.into_inner(),
    }
}

fn evaluate(
    source: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    overrides: &[(String, ParamValue)],
) -> Result<openrscad_eval::EvalOutput, String> {
    let mut program = openrscad_syntax::parse(source)
        .map_err(|e| format!("Syntax error on line {}: {e}", line(source, e.span.start)))?;
    // Patch the in-memory AST so the normal bounded evaluator can still be used.
    for stmt in &mut program {
        if let Stmt::Assign { name, value } = &mut stmt.node
            && let Some((_, replacement)) = overrides.iter().find(|(key, _)| key == name)
        {
            *value = match replacement {
                ParamValue::Number(n) => Expr::Number(*n),
                ParamValue::Bool(b) => Expr::Bool(*b),
                _ => continue,
            };
        }
    }
    openrscad_eval::eval_program_with_budget(&program, resolver, directory, EVALUATION_BUDGET)
        .map_err(|e| match &e.span {
            Some(span) => format!("Evaluation error on line {}: {e}", line(source, span.start)),
            None => format!("Evaluation error: {e}"),
        })
}

fn render(
    source: &str,
    resolver: &dyn FileResolver,
    directory: &str,
    overrides: &[(String, ParamValue)],
) -> Result<Rendered, String> {
    let evaluated = evaluate(source, resolver, directory, overrides)?;
    let (mesh, geometry) = openrscad_geom::render_cached_diag(
        &evaluated.node,
        &ManifoldKernel::new(),
        &mut GeomCache::new(),
    )
    .map_err(|e| format!("Geometry error: {e}"))?;
    if !geometry.errors.is_empty() {
        return Err(format!("Geometry error: {}", geometry.errors.join("\n")));
    }
    let mesh = if mesh.tris.is_empty() {
        Mesh::default()
    } else {
        Mesh::from_triangles(&mesh.verts, &mesh.tris).map_err(|e| e.to_string())?
    };
    let diagnostics = evaluated
        .echoes
        .into_iter()
        .chain(
            evaluated
                .warnings
                .into_iter()
                .map(|w| format!("Warning: {}", w.message)),
        )
        .chain(
            geometry
                .warnings
                .into_iter()
                .map(|w| format!("Warning: {w}")),
        )
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Rendered {
        mesh,
        diagnostics,
        outline: Vec::new(),
        step_issues: BTreeMap::new(),
        bodies: Vec::new(),
    })
}

fn line(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset.min(source.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

#[derive(Default)]
struct DiskFiles {
    dependencies: RefCell<BTreeSet<PathBuf>>,
}

pub fn dependency_path(path: &Path) -> PathBuf {
    path.canonicalize()
        .ok()
        .or_else(|| Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?)))
        .unwrap_or_else(|| path.to_owned())
}

impl DiskFiles {
    fn track(&self, path: &str, from_dir: &str) -> PathBuf {
        let file = Path::new(from_dir).join(path);
        self.dependencies
            .borrow_mut()
            .insert(dependency_path(&file));
        file
    }
}

impl FileResolver for DiskFiles {
    fn load(&self, path: &str, from_dir: &str) -> Option<LoadedFile> {
        let file = self.track(path, from_dir);
        Some(LoadedFile {
            key: file.canonicalize().ok()?.to_str()?.into(),
            source: fs::read_to_string(&file).ok()?,
            dir: file.parent()?.to_str()?.into(),
        })
    }

    fn load_bytes(&self, path: &str, from_dir: &str) -> Option<Vec<u8>> {
        fs::read(self.track(path, from_dir)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_an_untitled_buffer_without_a_file() {
        let output = render_buffer("cube([10, 20, 5]);", None).unwrap();
        assert_eq!(output.mesh.triangle_count(), 12);
    }

    #[test]
    fn parameter_overrides_apply_to_the_render_snapshot() {
        let source = "/* [Parameters] */\n// Width in millimeters\nwidth = 10; // [1:1:20]\nshow = true;\n/* [Hidden] */\nheight = 2;\nif (show) cube([width, width, height]);";
        let schema = parameters(source).unwrap();
        assert_eq!(schema.len(), 2);
        assert!(matches!(
            schema[0].control,
            Control::Slider {
                min: 1.0,
                max: 20.0,
                ..
            }
        ));
        assert_eq!(
            schema[0].description.as_deref(),
            Some("Width in millimeters")
        );
        let overrides = [("width".to_owned(), ParamValue::Number(15.0))];
        let adjusted = render_with_parameters(source, None, &overrides).unwrap();
        assert!(
            adjusted
                .mesh
                .positions
                .iter()
                .any(|vertex| vertex[0] == 15.0)
        );
        let hidden = [("show".to_owned(), ParamValue::Bool(false))];
        assert!(
            render_with_parameters(source, None, &hidden)
                .unwrap()
                .mesh
                .is_empty()
        );
        assert!(
            render_buffer(source, None)
                .unwrap()
                .mesh
                .positions
                .iter()
                .any(|vertex| vertex[0] == 10.0)
        );
    }

    #[test]
    fn library_definitions_render_successfully_without_geometry() {
        let output = render_buffer("module part() { cube(10); }", None).unwrap();
        assert!(output.mesh.is_empty());
    }

    #[test]
    fn renders_nested_relative_includes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let main = dir.path().join("model.scad");
        let nested = dir.path().join("nested");
        fs::create_dir(&nested)?;
        fs::write(&main, "include <nested/main.scad>\nmodel();\n")?;
        fs::write(nested.join("main.scad"), "use <shape.scad>\n")?;
        fs::write(
            nested.join("shape.scad"),
            "module model() { cube([11, 12, 13]); }\n",
        )?;
        let tracked = render_tracked(&fs::read_to_string(&main)?, Some(&main), &[]);
        assert_eq!(
            tracked.dependencies,
            BTreeSet::from([
                nested.join("main.scad").canonicalize()?,
                nested.join("shape.scad").canonicalize()?,
            ])
        );
        let output = tracked.result?;
        let bounds: [f32; 3] = std::array::from_fn(|i| {
            output
                .mesh
                .positions
                .iter()
                .map(|p| p[i])
                .fold(0., f32::max)
        });
        assert_eq!(bounds, [11., 12., 13.]);
        let unsaved = "include <nested/main.scad>\nscale([2, 1, 1]) model();\n";
        let edited = render_buffer(unsaved, Some(&main))?;
        assert_eq!(
            edited
                .mesh
                .positions
                .iter()
                .map(|p| p[0])
                .fold(0., f32::max),
            22.
        );
        assert_ne!(fs::read_to_string(&main)?, unsaved);
        Ok(())
    }

    #[test]
    fn tracks_missing_dependencies() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let main = dir.path().join("main.scad");
        let dependency = dir.path().join("missing.scad");
        let output = render_tracked("include <missing.scad>\ncube(1);", Some(&main), &[]);
        assert_eq!(
            output.dependencies,
            BTreeSet::from([dependency_path(&dependency)])
        );
        Ok(())
    }

    #[test]
    fn reports_a_syntax_error_and_can_render_again() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("model.scad");
        fs::write(&path, "// invalid\ncube(;\n")?;
        assert!(
            render_file(&path)
                .err()
                .unwrap()
                .starts_with("Syntax error on line 2:")
        );
        fs::write(&path, "cube(5);\n")?;
        assert!(!render_file(&path)?.mesh.is_empty());
        Ok(())
    }
}
