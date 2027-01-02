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

#[cfg(feature = "solidcraft")]
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "Studio GPU workflow verified on macOS"
)]
fn studio_mode_uses_the_viewport_and_keeps_modeling_controls_separate() {
    let ui = Headless::new();
    let model =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/solidcraft/studio.scadence");
    let capture = || Capture {
        input: Some(&model),
        ..Capture::default()
    };
    let events = [tap(1., "studio-enter"), tap(1.7, "studio-eye-hidden")];
    let before = ui.path("studio-before.png");
    let studio = ui.capture(
        "studio-mode",
        &events,
        2.3,
        Capture {
            snap: Some(&before),
            ..capture()
        },
    );
    assert!(studio.find("studio-preview").is_some());
    assert!(studio.find("viewport-toolbar").is_some());
    assert_eq!(studio.item("studio-exit")["label"], "Modeling");
    assert!(studio.find("preview-surface").is_none());
    assert!(studio.find("studio-result-dialog").is_none());
    assert!(
        studio.item("studio-eye-hidden")["label"]
            .as_str()
            .unwrap()
            .starts_with("Hide ")
    );
    let after = ui.path("studio-after.png");
    let orbit = json!({"t":2.0,"type":"drag","x":610,"y":408,"dx":115,"dy":15,"dur":0.32});
    let rotated = ui.capture(
        "studio-orbit",
        &[events[0].clone(), events[1].clone(), orbit],
        2.4,
        Capture {
            snap: Some(&after),
            ..capture()
        },
    );
    assert!(rotated.find("studio-result-dialog").is_none());
    assert!(rotated.find("studio-cancel-render").is_none());
    assert!(rotated.find("studio-change-material").is_none());
    let silhouette = |path: &Path| {
        let mut reader = png::Decoder::new(std::io::BufReader::new(File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        let channels = frame.color_type.samples();
        assert!(channels == 3 || channels == 4);
        pixels[..frame.buffer_size()]
            .chunks_exact(channels)
            .enumerate()
            .map(|(i, rgb)| {
                let (w, h) = (frame.width as usize, frame.height as usize);
                let (x, y) = (i % w, i / w);
                (w / 5..w * 4 / 5).contains(&x)
                    && (h / 4..h * 7 / 8).contains(&y)
                    && rgb[0] > rgb[2].saturating_add(12)
            })
            .collect::<Vec<_>>()
    };
    let (a, b) = (silhouette(&before), silhouette(&after));
    assert!(a.iter().filter(|&&solid| solid).count() > 100);
    assert!(b.iter().filter(|&&solid| solid).count() > 100);
    assert!(
        a.iter()
            .zip(b)
            .filter(|(before, after)| **before != *after)
            .count()
            > 100
    );
    let modeled = ui.capture(
        "back-to-modeling",
        &[
            events[0].clone(),
            events[1].clone(),
            tap(2.2, "studio-exit"),
        ],
        2.9,
        capture(),
    );
    assert!(modeled.find("studio-preview").is_none() && modeled.find("preview-surface").is_some());
    assert_eq!(modeled.item("studio-enter")["label"], "Studio");
    assert!(modeled.find("viewport-toolbar").is_some());
    assert!(
        modeled.item("model-item-eye-hidden")["label"]
            .as_str()
            .unwrap()
            .starts_with("Show ")
    );
}

#[cfg(feature = "solidcraft")]
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "Studio GPU workflow verified on macOS"
)]
fn studio_picks_the_front_solid_after_orbiting_zooming_and_panning() {
    let ui = Headless::new();
    let model = ui.path("shot.scadence");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/solidcraft/studio.scadence");
    fs::copy(fixture, &model).unwrap();
    let events = [
        tap(1., "studio-enter"),
        json!({"t":1.8,"type":"drag","x":610,"y":408,"dx":115,"dy":15,"dur":0.32}),
        json!({"t":2.25,"type":"wheel","x":634,"y":435,"dy":100}),
        json!({"t":2.4,"type":"wheel","x":634,"y":435,"dy":-30}),
        json!({"t":2.55,"type":"drag","button":"secondary","x":634,"y":435,"dx":75,"dy":0,"dur":0.25}),
        json!({"t":2.9,"type":"drag","button":"middle","x":709,"y":435,"dx":-30,"dy":0,"dur":0.25}),
        json!({"t":3.25,"type":"tap","x":679,"y":435}),
        menu(3.4, "file-save"),
    ];
    let picked = ui.capture(
        "studio-pick",
        &events,
        3.6,
        Capture {
            input: Some(&model),
            ..Capture::default()
        },
    );
    assert!(picked.find("studio-material-body-print").is_some());
    assert!(picked.find("studio-material-body-backdrop").is_none());
    let source = fs::read_to_string(&model).unwrap();
    let parsed = scadence_openscad::model::read(&source).unwrap();
    let camera = parsed.studio_settings().unwrap().camera;
    assert!(
        (camera.zoom - 0.35_f32.exp()).abs() < 1e-5,
        "saved zoom: {}",
        camera.zoom
    );
    // Both drags are horizontal and move the target by a net 45 viewport pixels.
    let width = picked.item("studio-preview")["rect"][2].as_f64().unwrap() as f32;
    let fit_height = width * (9. / 16.);
    let scale = fit_height * camera.zoom / (2. * 3.8 * (0.55_f32 / 2.).tan());
    let distance = camera.pan[0].hypot(camera.pan[1]);
    assert!(
        (distance * scale - 45.).abs() < 0.1,
        "saved pan: {:?}",
        camera.pan
    );
    assert!(camera.pan[2].abs() < 1e-5);
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "headless GPU workflow verified on macOS"
)]
fn shared_items_panel_browses_project_without_a_model_and_with_text() {
    let ui = Headless::new();
    let folder = ui.path("project");
    fs::create_dir(&folder).unwrap();
    let notes = folder.join("notes.txt");
    fs::write(&notes, "Project notes\n").unwrap();
    let opening = [menu(0.1, "file-open-folder"), dialog(0.3, &folder)];
    let default = ui.run("project-hidden", &opening, 0.9);
    assert!(default.find("project-empty").is_some());
    assert!(default.find("panel-items-tab").is_some());
    assert!(default.find("project-tree").is_none());
    let mut events = opening.to_vec();
    events.push(tap(0.8, "panel-project-tab"));
    let project = ui.run("project-panel", &events, 1.15);
    assert!(project.find("model-items").is_some() && project.find("project-tree").is_some());
    let file = project
        .elements
        .iter()
        .find_map(|e| {
            e["key"]
                .as_str()
                .filter(|key| key.starts_with("project:") && key.ends_with("/notes.txt"))
        })
        .unwrap();
    events.push(tap(1.3, file));
    let text = ui.run("project-text-tab", &events, 1.7);
    assert_eq!(text.item("tab-0")["label"], "notes.txt");
    assert!(text.find("project-tree").is_some());
    events.push(tap(2.3, "panel-items-tab"));
    let items = ui.run("project-items-again", &events, 3.2);
    assert!(items.find("model-items").is_some() && items.find("project-tree").is_none());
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
