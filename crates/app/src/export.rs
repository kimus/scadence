use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};

use scadence_openscad::{ParamValue, model, render_model};
use scadence_viewport::Mesh;

mod desktop;
pub(super) use desktop::{Desktop, choose_output, poll_desktop, status};

mod mesh;
mod native;
mod scad;
mod stl;
mod threemf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Format {
    Scadence,
    OpenScad,
    Stl,
    ThreeMf,
    SolidCraft,
}

const CONVERSIONS: &[(Format, &[Format])] = &[
    (
        Format::Scadence,
        &[
            Format::Stl,
            Format::ThreeMf,
            Format::OpenScad,
            #[cfg(feature = "solidcraft")]
            Format::SolidCraft,
        ],
    ),
    (Format::OpenScad, &[Format::Scadence]),
];

impl Format {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Scadence => "scadence",
            Self::OpenScad => "scad",
            Self::Stl => "stl",
            Self::ThreeMf => "3mf",
            Self::SolidCraft => "sc",
        }
    }

    pub(crate) fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?;
        if extension.eq_ignore_ascii_case("solidcraft") {
            return Some(Self::SolidCraft);
        }
        [
            Self::Scadence,
            Self::OpenScad,
            Self::Stl,
            Self::ThreeMf,
            Self::SolidCraft,
        ]
        .into_iter()
        .find(|format| extension.eq_ignore_ascii_case(format.extension()))
    }

    pub(crate) fn destinations(self) -> &'static [Self] {
        CONVERSIONS
            .iter()
            .find(|(input, _)| *input == self)
            .map_or(&[], |(_, outputs)| outputs)
    }
}

pub(crate) struct Source {
    pub(crate) format: Format,
    pub(crate) text: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) overrides: Vec<(String, ParamValue)>,
}

pub(crate) struct Request {
    pub(crate) source: Source,
    pub(crate) output: PathBuf,
    pub(crate) format: Format,
}

impl Request {
    pub(crate) fn new(source: Source, output: PathBuf) -> Result<Self, String> {
        let format = destination_format(source.format, &output)?;
        Ok(Self {
            source,
            output,
            format,
        })
    }

    pub(crate) fn completion(&self) -> String {
        if self.format == Format::Scadence {
            format!(
                "Imported geometry into {}. No editable feature history was reconstructed.",
                self.output.display()
            )
        } else if self.format == Format::SolidCraft {
            format!("Exported SolidCraft design to {}", self.output.display())
        } else {
            format!("Exported geometry to {}", self.output.display())
        }
    }

    pub(crate) fn convert(&self, replace: bool) -> Result<(), String> {
        if self.format == Format::SolidCraft {
            return publish(self, replace, |staged| {
                let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
                let design = folder.path().join("design.sc");
                crate::solidcraft::save_design(&self.source.text, &design)?;
                let mut file = File::open(design)
                    .map_err(|error| format!("Cannot read SolidCraft export: {error}"))?;
                io::copy(&mut file, staged)
                    .map_err(|error| format!("Cannot write SolidCraft export: {error}"))?;
                Ok(())
            });
        }
        publish(self, replace, |staged| {
            let mut writer = BufWriter::new(staged);
            let result = if self.format == Format::Scadence {
                let mesh = native::evaluate(&self.source)?;
                native::write(&mut writer, &mesh)
            } else {
                let bodies = finished_bodies(&self.source)?
                    .into_iter()
                    .map(|body| {
                        Ok(mesh::IndexedBody {
                            name: body.name,
                            mesh: mesh::IndexedMesh::new(&body.mesh)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                match self.format {
                    Format::Stl => stl::write(&mut writer, &bodies),
                    Format::ThreeMf => threemf::write(&mut writer, &bodies),
                    Format::OpenScad => scad::write(&mut writer, &bodies),
                    Format::Scadence | Format::SolidCraft => {
                        unreachable!("handled outside the mesh writers")
                    }
                }
            };
            result.and_then(|_| writer.flush()).map_err(|error| {
                format!("Cannot write .{} export: {error}", self.format.extension())
            })
        })
    }
}

pub(crate) fn run_cli(args: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let mut args = args.into_iter();
    let (Some(input), Some(option), Some(output), None) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return Err("Usage: scadence export <input> --output <path>".into());
    };
    if option != "--output" {
        return Err("Usage: scadence export <input> --output <path>".into());
    }
    let input = PathBuf::from(input);
    let output = PathBuf::from(output);
    let format =
        Format::from_path(&input).ok_or_else(|| unsupported(extension(&input), &output))?;
    destination_format(format, &output)?;
    let path = std::path::absolute(input).map_err(|error| error.to_string())?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    let request = Request::new(
        Source {
            format,
            text,
            path: Some(path),
            overrides: Vec::new(),
        },
        output,
    )?;
    request.convert(false)?;
    println!("{}", request.completion());
    Ok(())
}

fn destination_format(input: Format, output: &Path) -> Result<Format, String> {
    Format::from_path(output)
        .filter(|format| input.destinations().contains(format))
        .ok_or_else(|| unsupported(input.extension(), output))
}

struct Body {
    name: String,
    mesh: Mesh,
}

fn finished_bodies(source: &Source) -> Result<Vec<Body>, String> {
    let model = model::read(&source.text)?;
    let rendered = crate::solidcraft::finished(&source.text, || {
        render_model(&source.text, source.path.as_deref()).result
    })?;
    if let Some((feature, issue)) = model.features.iter().find_map(|feature| {
        let issue = rendered.step_issues.get(&feature.binding)?;
        (!issue.blocked).then_some((feature, issue))
    }) {
        return Err(format!(
            "{} {}: {}",
            feature.operation(),
            feature.binding,
            issue.message
        ));
    }
    if !rendered.step_issues.is_empty() || !rendered.failed_bodies.is_empty() {
        return Err("The model has unresolved modeling steps".into());
    }
    let mut meshes: BTreeMap<_, _> = rendered.bodies.into_iter().collect();
    let bodies: Vec<_> = model
        .bodies()
        .filter(|feature| !feature.body.hidden)
        .filter_map(|feature| {
            let mesh = meshes.remove(&feature.body.id)?;
            (!mesh.is_empty()).then(|| Body {
                name: feature.body.name.clone(),
                mesh,
            })
        })
        .collect();
    if bodies.is_empty() {
        return Err("The model has no visible finished solids".into());
    }
    Ok(bodies)
}

// Writer closures finish their format (including container trailers) before publishing.
fn publish<T>(
    request: &Request,
    replace: bool,
    write: impl FnOnce(&mut File) -> Result<T, String>,
) -> Result<T, String> {
    let output = std::path::absolute(&request.output).map_err(|error| error.to_string())?;
    check_destination(request.source.path.as_deref(), &output, replace)?;
    let parent = output
        .parent()
        .ok_or("Missing export destination directory")?;
    let mut staged = tempfile::Builder::new()
        .prefix(".scadence-export-")
        .tempfile_in(parent)
        .map_err(|error| format!("Cannot stage export in {}: {error}", parent.display()))?;
    let result = write(staged.as_file_mut())?;
    staged
        .flush()
        .and_then(|_| staged.as_file().sync_all())
        .map_err(|error| format!("Cannot finalize {}: {error}", output.display()))?;
    check_destination(request.source.path.as_deref(), &output, replace)?;
    let published = if replace {
        staged.persist(&output)
    } else {
        staged.persist_noclobber(&output)
    };
    published.map_err(|error| format!("Cannot publish {}: {}", output.display(), error.error))?;
    Ok(result)
}

fn check_destination(source: Option<&Path>, output: &Path, replace: bool) -> Result<(), String> {
    let existing = match output.symlink_metadata() {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(format!("Cannot inspect {}: {error}", output.display())),
    };
    if let Some(source) = source {
        let source = std::path::absolute(source).map_err(|error| error.to_string())?;
        let aliases = if source == output {
            true
        } else if existing {
            match same_file::is_same_file(&source, output) {
                Ok(aliases) => aliases,
                // Either the source was removed after opening its buffer or the output is a
                // dangling symlink. Neither can alias a currently existing source file.
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => {
                    return Err(format!(
                        "Cannot compare the source and destination: {error}"
                    ));
                }
            }
        } else {
            false
        };
        if aliases {
            return Err("The export destination is the source document".into());
        }
    }
    if existing && !replace {
        return Err(format!(
            "Export destination already exists: {}",
            output.display()
        ));
    }
    Ok(())
}

fn extension(path: &Path) -> &str {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("(no extension)")
}

fn unsupported(input: &str, output: &Path) -> String {
    let mut error = format!(
        "Unsupported export from .{input} to .{}. Supported conversions:",
        extension(output)
    );
    for (input, outputs) in CONVERSIONS {
        for output in *outputs {
            write!(error, " .{} → .{};", input.extension(), output.extension()).unwrap();
        }
    }
    error.pop();
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(format: Format) -> Source {
        Source {
            format,
            text: "cube(5);".into(),
            path: Some("project/part.scad".into()),
            overrides: Vec::new(),
        }
    }

    #[test]
    fn evaluates_the_snapshot_and_keeps_only_current_visible_bodies() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("part.scadence");
        std::fs::write(
            &path,
            "// scadence-model:1\nconst stale = box({ size: [1,1,1] });",
        )
        .unwrap();
        let input = Source {
            text: r#"// scadence-model:1
const guide = rectangle({ at: [0,0], size: [50,50] });
const plate = box({ size: [10,10,4] });
const cutter = box({ at: [3,3,0], size: [2,2,5] });
const finished = subtract(plate, cutter);
const z_body = box({ at: [20,0,0], size: [2,2,2] });
const a_body = box({ at: [30,0,0], size: [2,2,2] });
view({ items: { plate: { name: "Plate" }, cutter: { visible: false }, z_body: { name: "First" }, a_body: { name: "Second" } } });
"#.into(),
            path: Some(path),
            ..source(Format::Scadence)
        };
        let bodies = finished_bodies(&input).unwrap();
        assert_eq!(
            bodies
                .iter()
                .map(|body| body.name.as_str())
                .collect::<Vec<_>>(),
            ["Plate", "First", "Second"]
        );
        assert!(bodies[0].mesh.triangle_count() > 12); // The cut, not the original box.
        assert!(bodies[1].mesh.positions.iter().all(|p| p[0] >= 20.));
    }

    #[test]
    fn rejects_empty_or_unresolved_native_models() {
        let input = |text: &str| Source {
            text: format!("// scadence-model:1\n{text}"),
            ..source(Format::Scadence)
        };
        for source in [
            "const guide = rectangle({ at: [0,0], size: [2,2] });",
            "const box_1 = box({ size: [5,5,5] }); view({ items: { box_1: { visible: false } } });",
        ] {
            assert!(
                finished_bodies(&input(source))
                    .err()
                    .unwrap()
                    .contains("no visible finished solids")
            );
        }
        let source = r#"const block = box({ size: [1,10,10] });
const independent = box({ at: [20,0,0], size: [5,5,5] });
const eased = chamfer(block, { edges: [block.edge("top", "right")], distance: 2 });"#;
        assert!(
            finished_bodies(&input(source))
                .err()
                .unwrap()
                .contains("Chamfer eased:")
        );
    }

    #[test]
    fn publishes_the_completed_file() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("part.stl");
        let request = Request::new(source(Format::Scadence), output.clone())
            .ok()
            .unwrap();
        publish(&request, false, |staged| {
            assert!(!output.exists());
            staged
                .write_all(b"completed mesh")
                .map_err(|error| error.to_string())
        })
        .unwrap();
        assert_eq!(std::fs::read(output).unwrap(), b"completed mesh");
    }

    fn assert_no_staging(dir: &Path) {
        assert!(std::fs::read_dir(dir).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".scadence-export-")
        }));
    }

    #[test]
    fn refuses_source_aliases_even_with_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let source_path = dir.path().join("source.scadence");
        std::fs::write(&source_path, b"native document").unwrap();
        let hard = dir.path().join("hard.stl");
        std::fs::hard_link(&source_path, &hard).unwrap();
        let check = |alias: PathBuf| {
            let mut input = source(Format::Scadence);
            input.path = Some(source_path.clone());
            let request = Request::new(input, alias).ok().unwrap();
            let error = publish::<()>(&request, true, |_| {
                panic!("must not write to a source alias")
            })
            .unwrap_err();
            assert!(error.contains("source document"), "{error}");
        };
        check(hard);
        #[cfg(unix)]
        {
            let symlink = dir.path().join("soft.stl");
            std::os::unix::fs::symlink(&source_path, &symlink).unwrap();
            check(symlink);
        }
        assert_eq!(std::fs::read(source_path).unwrap(), b"native document");
        assert_no_staging(dir.path());
    }

    #[test]
    fn leaves_existing_files_intact_on_write_error_or_late_collision() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("part.3mf");
        let request = Request::new(source(Format::Scadence), output.clone())
            .ok()
            .unwrap();
        std::fs::write(&output, b"previous export").unwrap();
        assert!(publish::<()>(&request, false, |_| panic!("must not clobber")).is_err());
        let result = publish::<()>(&request, true, |staged| {
            staged.write_all(b"partial archive").unwrap();
            Err("archive finalization failed".into())
        });
        assert_eq!(result.unwrap_err(), "archive finalization failed");
        assert_eq!(std::fs::read(&output).unwrap(), b"previous export");
        std::fs::remove_file(&output).unwrap();
        let result = publish(&request, false, |staged| {
            staged.write_all(b"complete archive").unwrap();
            std::fs::write(&output, b"another process's export").unwrap();
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(output).unwrap(), b"another process's export");
        assert_no_staging(dir.path());
    }

    #[test]
    fn publication_failure_does_not_remove_an_existing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("part.stl");
        std::fs::create_dir(&output).unwrap();
        let request = Request::new(source(Format::Scadence), output.clone())
            .ok()
            .unwrap();
        let error = publish(&request, true, |staged| {
            staged
                .write_all(b"new mesh")
                .map_err(|error| error.to_string())
        })
        .unwrap_err();
        assert!(error.contains("Cannot publish"), "{error}");
        assert!(output.is_dir());
        assert_no_staging(dir.path());
    }

    #[cfg(feature = "solidcraft")]
    #[test]
    fn solidcraft_export_reopens_with_editable_features_and_visibility() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("part.sc");
        let text = "// scadence-model:1\nconst width = parameter(10);\nconst plate = box({ size:[width,8,4] });\nconst hidden = box({ at:[25,0,0], size:[2,2,2] });\nview({ items: { hidden: { visible: false } } });";
        let request = Request::new(
            Source {
                text: text.into(),
                ..source(Format::Scadence)
            },
            path.clone(),
        )
        .unwrap();
        request.convert(false).unwrap();
        let mut session = solidcraft_engine_app::session();
        session
            .execute("doc.open", &serde_json::json!({"path":path}))
            .unwrap();
        assert_eq!(session.doc.features.len(), 2);
        assert!(
            session
                .visibility
                .hidden_bodies
                .iter()
                .any(|id| id == "hidden")
        );
        session
            .execute(
                "parameters.change",
                &serde_json::json!({"name":"width","expression":"12"}),
            )
            .unwrap();
        let model = session.world_state().unwrap();
        let plate = model.body("plate").unwrap();
        assert!((plate.volume().unwrap() - 12. * 8. * 4.).abs() < 1e-6);
        assert_no_staging(dir.path());
    }

    #[cfg(feature = "solidcraft")]
    #[test]
    fn solidcraft_export_leaves_existing_file_on_unsupported_geometry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("part.solidcraft");
        std::fs::write(&path, "original").unwrap();
        let request = Request::new(Source {
            text: "// scadence-model:1\nconst imported = importedMesh({ vertices:[[0,0,0],[1,0,0],[0,1,0],[0,0,1]], faces:[[0,2,1],[0,1,3],[0,3,2],[1,2,3]] });".into(),
            ..source(Format::Scadence)
        }, path.clone()).unwrap();
        assert!(
            request
                .convert(true)
                .unwrap_err()
                .contains("embedded meshes")
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original");
        assert_no_staging(dir.path());
    }

    #[test]
    fn selects_only_the_supported_extension_pairs() {
        for extension in ["stl", "3MF", "scad"] {
            let output: PathBuf = format!("out/part.{extension}").into();
            let request = Request::new(source(Format::Scadence), output.clone())
                .ok()
                .unwrap();
            assert_eq!(request.format, Format::from_path(&output).unwrap());
            assert_eq!(request.output, output);
        }
        let request = Request::new(source(Format::OpenScad), "part.scadence".into())
            .ok()
            .unwrap();
        assert_eq!(
            request.source.path.as_deref(),
            Some(Path::new("project/part.scad"))
        );
        assert_eq!(request.source.text, "cube(5);");
        assert!(request.source.overrides.is_empty());
        let error = Request::new(source(Format::Scadence), "part.step".into())
            .err()
            .unwrap();
        for conversion in [
            ".scadence → .stl",
            ".scadence → .3mf",
            ".scadence → .scad",
            ".scad → .scadence",
        ] {
            assert!(error.contains(conversion), "{error}");
        }
    }
}
