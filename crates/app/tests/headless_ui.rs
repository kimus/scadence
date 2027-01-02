//! Native UI workflows driven through Rune's headless test interface.

#[path = "headless_ui/boolean.rs"]
mod boolean;
#[path = "headless_ui/constraints.rs"]
mod constraints;
#[path = "headless_ui/face_references.rs"]
mod face_references;
#[path = "headless_ui/pegboard.rs"]
mod pegboard;
#[path = "headless_ui/sketch_edits.rs"]
mod sketch_edits;
#[path = "headless_ui/solidcraft.rs"]
mod solidcraft;

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

// A single GPU and render worker can reliably meet the scripted timing windows.
static UI: Mutex<()> = Mutex::new(());

type Events = Vec<Value>;
type Pixel = [f64; 2];

struct Headless {
    root: tempfile::TempDir,
    _serial: MutexGuard<'static, ()>,
}

#[derive(Default)]
struct Capture<'a> {
    perspective: bool,
    snap: Option<&'a Path>,
    movie: Option<&'a Path>,
    size: Option<[u32; 2]>,
    input: Option<&'a Path>,
    empty_path: bool,
    solidcraft: Option<&'a Path>,
    solidcraft_native: bool,
    solidcraft_strict: bool,
}

impl Headless {
    fn new() -> Self {
        let serial = UI.lock().unwrap_or_else(|error| error.into_inner());
        Self {
            root: tempfile::tempdir().unwrap(),
            _serial: serial,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn run(&self, name: &str, events: &[Value], seconds: f64) -> Tree {
        self.capture(name, events, seconds, Capture::default())
    }

    fn capture(&self, name: &str, events: &[Value], seconds: f64, capture: Capture<'_>) -> Tree {
        let script = self.path(&format!("{name}.json"));
        let tree = self.path(&format!("{name}.tree.json"));
        let log = self.path(&format!("{name}.log"));
        let mut steps = Events::new();
        let mut opening = false;
        for step in events {
            steps.push(step.clone());
            if capture.perspective {
                continue;
            }
            if step["menu"] == "file-open" {
                opening = true;
            }
            let new_document = step["menu"] == "file-new";
            let opened = opening && step["type"] == "file-dialog";
            if opened {
                opening = false;
            }
            if new_document || (opened && step["path"].is_string()) {
                steps.push(menu(
                    step["t"].as_f64().unwrap() + 0.12,
                    "view-orthographic",
                ));
            }
        }
        steps.sort_by(|a, b| {
            a["t"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["t"].as_f64().unwrap())
        });
        fs::write(&script, serde_json::to_vec(&steps).unwrap()).unwrap();
        let fps = if capture.movie.is_some() { 30 } else { 60 };
        let frames = (seconds * f64::from(fps)) as u32;
        let mut command = Command::new(env!("CARGO_BIN_EXE_scadence"));
        command.env("XDG_CACHE_HOME", self.path("cache"));
        if capture.empty_path {
            command.env("PATH", "");
        }
        if let Some(path) = capture.solidcraft {
            command.env("SCADENCE_SOLIDCRAFT_CLI", path);
        }
        if capture.solidcraft_native {
            command.env("SCADENCE_SOLIDCRAFT_NATIVE", "1");
        }
        if capture.solidcraft_strict {
            command.env("SCADENCE_SOLIDCRAFT_STRICT", "1");
        }
        if let Some(input) = capture.input {
            command.arg(input);
        }
        if let Some([w, h]) = capture.size {
            command.args(["--size", &format!("{w}x{h}")]);
        }
        command
            .current_dir(self.root.path())
            .arg("--script")
            .arg(script)
            .args(["--realtime", "--frames", &frames.to_string(), "--tree"])
            .arg(&tree)
            .stdout(Stdio::null())
            .stderr(File::create(&log).unwrap());
        if let Some(path) = capture.snap {
            command.arg("--snap").arg(path);
        }
        if let Some(path) = capture.movie {
            command.arg("--video").arg(path).args(["--fps", "30"]);
        }
        let mut child = command.spawn().unwrap();
        let limit = if capture.movie.is_some() {
            180.
        } else {
            (seconds + 15.).max(30.)
        };
        let deadline = Instant::now() + Duration::from_secs_f64(limit);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{name} timed out:\n{}", fs::read_to_string(&log).unwrap());
            }
            thread::sleep(Duration::from_millis(25));
        };
        let log = fs::read_to_string(log).unwrap();
        assert!(status.success(), "{name}: {status}\n{log}");
        for line in log.lines() {
            assert!(
                !(line.contains("focusable button has no name")
                    && line.contains("preview-surface"))
                    && !(line.contains("unkeyed sibling shift")
                        && (line.contains("project-tabs") || line.contains("model-action-rail"))),
                "{name}: {line}"
            );
        }
        let output: Value = serde_json::from_slice(&fs::read(tree).unwrap()).unwrap();
        Tree {
            name: name.into(),
            elements: output["elements"].as_array().unwrap().clone(),
        }
    }
}

struct Tree {
    name: String,
    elements: Vec<Value>,
}

impl Tree {
    fn find(&self, key: &str) -> Option<&Value> {
        self.elements.iter().find(|e| e["key"] == key)
    }

    fn item(&self, key: &str) -> &Value {
        self.find(key)
            .unwrap_or_else(|| panic!("{}: missing element {key}", self.name))
    }

    fn rect(&self) -> [f64; 4] {
        std::array::from_fn(|i| self.item("preview-surface")["rect"][i].as_f64().unwrap())
    }

    fn has_text(&self, fragment: &str) -> bool {
        self.elements.iter().any(|e| {
            e["text"]
                .as_str()
                .is_some_and(|text| text.contains(fragment))
        })
    }

    fn rendered(&self) -> bool {
        self.elements.iter().any(|e| {
            e["text"]
                .as_str()
                .is_some_and(|s| s.starts_with("Rendered "))
        })
    }
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn startup_opens_documents_and_reports_missing_files() {
    let ui = Headless::new();
    let model =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/pegboard-finished.scadence");
    let opened = ui.capture(
        "startup-open",
        &[],
        12.,
        Capture {
            input: Some(&model),
            ..Capture::default()
        },
    );
    assert_eq!(opened.item("tab-0")["label"], "pegboard-finished.scadence");
    assert!(opened.rendered());

    let missing = ui.capture(
        "startup-missing",
        &[],
        0.6,
        Capture {
            input: Some(Path::new("no-such-file.scadence")),
            ..Capture::default()
        },
    );
    assert!(missing.has_text("Open failed for no-such-file.scadence"));
    let blank = ui.run("startup-blank", &[], 0.6);
    assert!(!blank.elements.iter().any(|e| e["role"] == "tab"));
    let new = ui.run("startup-new", &[menu(0.05, "file-new")], 0.8);
    assert!(new.elements.iter().any(|e| e["role"] == "tab"));
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "native video encoding requires macOS"
)]
fn menu_exports_a_native_movie_without_external_encoders() {
    let ui = Headless::new();
    let model = ui.path("movie.scadence");
    let source = "// scadence-model:1\nconst first = box({ size: [10, 10, 4] });\n";
    fs::write(&model, source).unwrap();
    let output = ui.path("build.mp4");
    let view = ui.capture(
        "export-movie",
        &[menu(0.65, "file-export-build-movie"), dialog(0.95, &output)],
        9.,
        Capture {
            input: Some(&model),
            empty_path: true,
            ..Capture::default()
        },
    );
    assert!(view.has_text("Build movie saved to "));
    let bytes = fs::read(output).unwrap();
    assert_eq!(bytes.get(4..8), Some(b"ftyp".as_slice()));
    assert!(bytes.windows(4).any(|tag| tag == b"avc1"));
    assert_eq!(fs::read_to_string(model).unwrap(), source);
}

fn menu(t: f64, name: &str) -> Value {
    json!({"t": t, "menu": name})
}

fn dialog(t: f64, path: &Path) -> Value {
    json!({"t": t, "type": "file-dialog", "path": path})
}

fn open(path: &Path) -> Events {
    vec![menu(0.15, "file-open"), dialog(0.35, path)]
}

fn tap(t: f64, key: &str) -> Value {
    json!({"t": t, "type": "tap", "key": key})
}

fn click(t: f64, [x, y]: Pixel) -> Value {
    json!({"t": t, "type": "tap", "x": x, "y": y})
}

fn key(t: f64, name: &str) -> Value {
    json!({"t": t, "type": "key", "name": name})
}

fn focus(t: f64, name: &str) -> Value {
    json!({"t": t, "focus_key": name})
}

fn paste(t: f64, text: &str) -> Value {
    json!({"t": t, "type": "paste", "text": text})
}

fn field(t: f64, name: &str, value: &str) -> [Value; 4] {
    [
        focus(t, name),
        json!({"t": t + 0.12, "type": "key", "name": "a", "cmd": true}),
        paste(t + 0.21, value),
        key(t + 0.33, "Enter"),
    ]
}

fn with(start: &[Value], more: impl IntoIterator<Item = Value>) -> Events {
    start.iter().cloned().chain(more).collect()
}

#[derive(Clone, Copy)]
struct Projection {
    rect: [f64; 4],
    center: [f64; 3],
    radius: f64,
    pitch: f64,
    yaw: f64,
    zoom: f64,
    fov: f64,
}

impl Projection {
    fn orbit(rect: [f64; 4], center: [f64; 3], radius: f64) -> Self {
        Self {
            rect,
            center,
            radius,
            pitch: -0.65,
            yaw: -0.5,
            zoom: 1.,
            fov: 0.,
        }
    }

    fn screen(self, point: [f64; 3]) -> Pixel {
        let [x, y, w, h] = self.rect;
        let [a, b, z] = std::array::from_fn(|i| point[i] - self.center[i]);
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let depth = cp * (sy * a + cy * b) + sp * z;
        let weight = 1.
            + 0.84 * (self.fov.to_radians() / 2.).tan() * self.zoom.min(1.) * depth / self.radius;
        let scale = 0.42 * self.zoom * w.min(h) / (self.radius * weight);
        [
            x + w / 2. + (cy * a - sy * b) * scale,
            y + h / 2. - (cp * z - sp * (sy * a + cy * b)) * scale,
        ]
    }
}
