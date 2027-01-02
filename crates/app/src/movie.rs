use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use scadence_openscad::{Rendered, replay::Replay};

use crate::{State, document::Document, modeling, tabs::Tab};

mod desktop;
pub(super) use desktop::{Desktop, choose_output, poll_desktop, run_worker, status};

const USAGE: &str = "Usage: scadence animate <file.scadence> --output <movie.mp4>";
const FPS: usize = 30;
const ACTION: usize = 27;
const HOLD: usize = 12;
const ORBIT: usize = 40;
const FINALE: usize = ORBIT + 18;

struct Snapshot {
    path: PathBuf,
    source: String,
}

impl Snapshot {
    fn read(path: &Path) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|error| error.to_string())?;
        let source = std::fs::read_to_string(&path)
            .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
        Ok(Self { path, source })
    }
}

fn paths(args: impl IntoIterator<Item = OsString>) -> Result<(PathBuf, PathBuf), String> {
    let mut args = args.into_iter();
    let (Some(input), Some(option), Some(output), None) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return Err(USAGE.into());
    };
    if option != "--output" {
        return Err(USAGE.into());
    }
    let (input, output) = (PathBuf::from(input), PathBuf::from(output));
    if input.extension() != Some("scadence".as_ref()) || output.extension() != Some("mp4".as_ref())
    {
        return Err(USAGE.into());
    }
    Ok((input, output))
}

pub fn run_cli(args: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let (input, output) = paths(args)?;
    let snapshot = Snapshot::read(&input)?;
    export(snapshot.source, Some(snapshot.path), &output, false)?;
    println!("Build movie saved to {}", output.display());
    Ok(())
}

pub(super) struct Session {
    replay: Replay,
    model: scadence_openscad::model::Model,
    cues: Vec<Cue>,
    finale: usize,
    camera_before: crate::movie_presentation::Shot,
    selection: crate::movie_presentation::Selection,
    staged: Option<Rendered>,
    committed: usize,
    frame: Option<usize>,
    finale_started: bool,
    error: Rc<RefCell<Option<String>>>,
    complete: Rc<Cell<bool>>,
}

#[derive(Clone, Copy)]
struct Cue {
    start: usize,
    action: usize,
}

impl Session {
    fn start(source: String, path: Option<PathBuf>) -> Result<State, String> {
        let document = Document::replay_snapshot(&source, path.clone());
        let model = scadence_openscad::model::read(&source)?;
        let replay = if crate::solidcraft::preferred() {
            Replay::new_from_source(source, path)?
        } else {
            Replay::new(source, path)?
        };
        if replay.steps().is_empty() {
            return Err(format!("{} has no modeling history", document.name()));
        }
        let mut state = State::default();
        state.tabs.push(document);
        let tab = state.tabs.active_mut().unwrap();
        tab.replay_boundary = Some(0);
        tab.model_ui.history = true;
        let mut finale = 0;
        let cues = replay
            .steps()
            .iter()
            .map(|step| {
                let action = model
                    .sketch(&step.outputs[0])
                    .map(crate::movie_presentation::sketch_frames)
                    .unwrap_or_else(|| {
                        let motion = crate::movie_presentation::treatment_frames(&model, step)
                            .unwrap_or(ACTION);
                        let (before, after) = crate::movie_presentation::click_frames(step);
                        motion + before + after
                    });
                let cue = Cue {
                    start: finale,
                    action,
                };
                finale += action + HOLD;
                cue
            })
            .collect();
        state.movie = Some(Self {
            replay,
            model,
            cues,
            finale,
            camera_before: crate::movie_presentation::Shot::capture(tab),
            selection: Default::default(),
            staged: None,
            committed: 0,
            frame: None,
            finale_started: false,
            error: Rc::default(),
            complete: Rc::default(),
        });
        Ok(state)
    }

    pub(super) fn poll(&mut self, tab: &mut Tab, now: f64) -> bool {
        let frame = (now * FPS as f64 + 1e-6).floor() as usize;
        if self.frame == Some(frame) || self.error.borrow().is_some() {
            return false;
        }
        self.frame = Some(frame);
        let previous_commit = self.committed;
        modeling::clear_replay_tools(tab);
        tab.movie_visual = Default::default();
        let ready = self
            .cues
            .partition_point(|cue| frame >= cue.start + cue.action);
        while self.committed < ready {
            self.stage();
            let Some(result) = self.staged.take() else {
                return true;
            };
            let step = &self.replay.steps()[self.committed];
            let first_solid = !result.mesh.is_empty() && tab.preview.latest.is_none();
            self.committed += 1;
            tab.replay_boundary = Some(step.declaration.end);
            let revision = tab.render_revision();
            modeling::sync_replay_visibility(tab);
            tab.preview.show_replay(
                revision,
                result,
                &tab.model_ui.filleted_bodies,
                &tab.model_ui.finished_cap_bodies,
            );
            if first_solid {
                crate::preview::fit(tab);
            }
        }
        let action = self.cues.get(self.committed).and_then(|cue| {
            frame
                .checked_sub(cue.start)
                .map(|local| (local, cue.action))
        });
        if let Some(playback) = action {
            if self.staged.is_none() {
                self.camera_before = crate::movie_presentation::Shot::capture(tab);
                self.selection = crate::movie_presentation::Selection::for_step(
                    tab,
                    &self.model,
                    &self.replay.steps()[self.committed],
                );
                self.stage();
            }
            if let Some(next) = &self.staged {
                crate::movie_presentation::present(
                    tab,
                    &self.model,
                    &self.replay.steps()[self.committed],
                    next,
                    self.camera_before,
                    &self.selection,
                    playback,
                );
            }
        } else if let Some(step) = self
            .committed
            .checked_sub(1)
            .and_then(|i| self.replay.steps().get(i))
            && frame < self.finale
        {
            tab.movie_visual.focus = crate::movie_presentation::focus_step(&self.model, step);
            tab.movie_visual.reveal = match step.operation {
                "Sketch" => Some(step.outputs[0].clone()),
                "Extrude" | "Linear Pattern" => self
                    .model
                    .by_binding(&step.outputs[0])
                    .map(|feature| feature.body.id.clone()),
                _ => None,
            };
        }
        let orbiting = frame
            .checked_sub(self.finale)
            .is_some_and(|elapsed| self.final_shot(tab, elapsed));
        self.complete.set(frame >= self.finale + ORBIT);
        action.is_some() || orbiting || previous_commit != self.committed
    }

    fn final_shot(&mut self, tab: &mut Tab, elapsed: usize) -> bool {
        if !self.finale_started {
            self.finale_started = true;
            let visible = scadence_viewport::Mesh {
                positions: tab
                    .preview
                    .bodies
                    .iter()
                    .filter(|(id, _)| !tab.model_ui.hidden_bodies.contains(id))
                    .flat_map(|(_, mesh)| mesh.positions.iter().copied())
                    .collect(),
                ..Default::default()
            };
            if !visible.positions.is_empty() {
                tab.camera.framing = Some(crate::preview::bounds(&visible));
            }
        }
        if elapsed > ORBIT {
            return false;
        }
        let default = crate::preview::Camera::default();
        let amount = (std::f32::consts::PI * elapsed as f32 / ORBIT as f32)
            .sin()
            .powi(2);
        tab.camera.yaw = default.yaw + 0.72 * amount;
        tab.camera.pitch = default.pitch - 0.21 * amount;
        true
    }

    fn stage(&mut self) {
        if self.staged.is_none() {
            let next = self.replay.advance_with(|source, path, step| {
                let snapshot = step.map_or(source, |step| &source[..step.declaration.end]);
                crate::solidcraft::finished(snapshot, || match step {
                    Some(step) => {
                        scadence_openscad::replay::render_boundary(source, path, step).result
                    }
                    None => scadence_openscad::render_model(source, path).result,
                })
            });
            match next {
                Some(Ok(render)) => self.staged = Some(render),
                Some(Err(error)) => {
                    self.error.replace(Some(error));
                }
                None => {}
            }
        }
    }
}

fn export(
    source: String,
    path: Option<PathBuf>,
    output: &Path,
    replace: bool,
) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("Native movie export is currently available only on macOS".into());
    }
    if output.extension() != Some("mp4".as_ref()) {
        return Err("The movie destination must end in .mp4".into());
    }
    let output = std::path::absolute(output).map_err(|error| error.to_string())?;
    if !replace && output.symlink_metadata().is_ok() {
        return Err(format!(
            "Movie destination already exists: {}",
            output.display()
        ));
    }
    if let Some(path) = &path
        && (path == &output
            || std::fs::canonicalize(path)
                .ok()
                .zip(output.canonicalize().ok())
                .is_some_and(|(source, output)| source == output))
    {
        return Err("The movie cannot replace its source document".into());
    }
    let state = Session::start(source, path)?;
    let session = state.movie.as_ref().unwrap();
    let error = session.error.clone();
    let complete = session.complete.clone();
    let frames = session.finale + FINALE;
    let temp = TempMovie::new(
        output
            .parent()
            .ok_or("Missing movie destination directory")?,
    )?;
    let movie = temp.0.join("capture.mp4");
    let config = rune::tooling::HeadlessStepperConfig::default()
        .fps(FPS as f64)
        .scale(2.)
        .gpu_timestamps(false);
    let mut capture = crate::build_app()
        .with_state(state)
        .headless_stepper(config)?;
    let mut encoder = None;
    for _ in 0..frames {
        let rendered = capture.step_and_read_rgba();
        if let Some(error) = error.take() {
            return Err(error);
        }
        let (frame, _) = rendered?;
        let encoder = match &mut encoder {
            Some(encoder) => encoder,
            None => encoder.insert(scadence_movie_encoder::Encoder::new(
                &movie,
                frame.width,
                frame.height,
                FPS as u32,
            )?),
        };
        encoder.write_rgba(&frame.bytes)?;
    }
    capture.finish()?;
    if !complete.get() {
        return Err("The movie replay did not complete".into());
    }
    encoder
        .ok_or("The movie recorder captured no frames")?
        .finish()?;
    if replace {
        std::fs::rename(movie, &output)
    } else {
        std::fs::hard_link(movie, &output)
    }
    .map_err(|error| format!("Cannot publish {}: {error}", output.display()))
}

struct TempMovie(PathBuf);

impl TempMovie {
    fn new(parent: &Path) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".scadence-movie-{}-{nonce}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!("Cannot record in {}: {error}", parent.display()));
                }
            }
        }
    }
}

impl Drop for TempMovie {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movie_presentation::{TOOL_CLICK_FRAMES, Tool, click_frames};

    fn time(movie: &Session, step: usize, progress: f64) -> f64 {
        let cue = movie.cues[step];
        let step = &movie.replay.steps()[step];
        let (lead, tail) = if step.operation == "Sketch" {
            (2 * TOOL_CLICK_FRAMES, 0)
        } else {
            click_frames(step)
        };
        let motion = cue.action - lead - tail;
        (cue.start + lead + ((motion - 1) as f64 * progress).round() as usize) as f64 / FPS as f64
    }

    #[test]
    fn requires_a_native_input_and_mp4_output() {
        let parse = |args: &[&str]| paths(args.iter().map(OsString::from));
        assert_eq!(
            parse(&["a.scadence", "--output", "b.mp4"]).unwrap(),
            ("a.scadence".into(), "b.mp4".into())
        );
        assert!(parse(&["a.scadence", "--output"]).is_err());
        assert!(parse(&["a.scad", "--output", "b.mp4"]).is_err());
        assert!(parse(&["a.scadence", "--output", "b.stl"]).is_err());
    }

    #[test]
    fn holds_the_previous_mesh_until_the_next_commit() {
        let source = "// scadence-model:1\nconst first = box({ size: [10,10,4] });\nconst next = box({ at: [20,0,0], size: [2,2,2] });";
        let mut state = Session::start(source.into(), None).unwrap();
        let movie = state.movie.as_mut().unwrap();
        let tab = state.tabs.active_mut().unwrap();
        let seconds = |frame| frame as f64 / FPS as f64;
        movie.poll(tab, 0.);
        assert_eq!(tab.replay_boundary, Some(0));
        assert!(tab.preview.latest.is_none());
        movie.poll(tab, seconds(movie.cues[0].action));
        assert_eq!(movie.committed, 1);
        let mesh = std::sync::Arc::downgrade(&tab.preview.latest.as_ref().unwrap().1);
        movie.poll(tab, time(movie, 1, 1.));
        assert!(mesh.ptr_eq(&std::sync::Arc::downgrade(
            &tab.preview.latest.as_ref().unwrap().1
        )));
        assert_eq!(movie.committed, 1);
        movie.poll(tab, seconds(movie.cues[1].start + movie.cues[1].action));
        assert_eq!(movie.committed, 2);
        assert!(mesh.upgrade().is_none());
    }

    #[test]
    fn pegboard_switches_tools_and_returns_to_default_camera() {
        let source = include_str!("../../../examples/pegboard-movie.scadence");
        let mut state = Session::start(source.into(), None).unwrap();
        let movie = state.movie.as_mut().unwrap();
        let tab = state.tabs.active_mut().unwrap();
        let seconds = |frame| frame as f64 / FPS as f64;
        assert_eq!(movie.cues[0].action, 96 + 2 * TOOL_CLICK_FRAMES);
        assert_eq!(movie.cues[1].action, ACTION + TOOL_CLICK_FRAMES);
        movie.poll(tab, seconds(movie.cues[0].start + TOOL_CLICK_FRAMES + 8));
        assert!(
            tab.movie_visual
                .click
                .as_ref()
                .is_some_and(|click| click.tool == Tool::Rectangle)
        );
        movie.poll(tab, time(movie, 0, 1.));
        assert!(modeling::workspace::editing(tab));
        assert_eq!(tab.camera.pitch, -std::f32::consts::FRAC_PI_2);
        assert!(!tab.movie_visual.strokes.is_empty());
        let plate_framing = tab.camera.framing.unwrap().radius;
        movie.poll(tab, time(movie, 1, 1.));
        assert!(modeling::extrude::current(tab).is_some());
        assert!(!tab.movie_visual.meshes.is_empty());
        assert_eq!(tab.camera.pitch, crate::preview::Camera::default().pitch);
        movie.poll(tab, time(movie, 2, 0.18));
        assert!(tab.movie_visual.focus);
        assert!(tab.movie_visual.strokes.is_empty());
        assert_eq!(tab.movie_visual.dots.len(), 1); // Center, before direction.
        assert!(tab.camera.framing.unwrap().radius < plate_framing / 5.);
        movie.poll(tab, time(movie, 2, 0.38));
        assert_eq!(tab.movie_visual.strokes.len(), 1); // The axis is now visible.
        assert_eq!(tab.movie_visual.dots.len(), 2);
        assert_eq!(
            tab.movie_visual.sketch_stage.as_deref(),
            Some("Slot · Set direction")
        );
        movie.poll(tab, time(movie, 2, 0.6));
        assert_eq!(
            tab.movie_visual.sketch_stage.as_deref(),
            Some("Slot · Set width")
        );
        movie.poll(tab, time(movie, 2, 0.75));
        assert_eq!(
            tab.movie_visual.sketch_stage.as_deref(),
            Some("Slot · Set length")
        );
        movie.poll(tab, time(movie, 2, 1.));
        assert!(tab.movie_visual.strokes[0].len() > 20); // Completed outline.
        movie.poll(tab, time(movie, 4, 1.));
        assert!(!tab.movie_visual.meshes.is_empty());
        assert!(tab.camera.framing.unwrap().radius > plate_framing / 2.);
        movie.poll(tab, time(movie, 8, 1.));
        assert_eq!(tab.movie_visual.ghost.as_deref(), Some("pattern_4"));
        movie.poll(tab, time(movie, 10, 0.34));
        let crate::movie_presentation::Selection::Edges(rim) = &movie.selection else {
            panic!("expected selectable edges on the top rim");
        };
        assert_eq!(rim.len(), 8);
        assert_eq!(
            tab.movie_visual.highlights,
            rim[0].iter().map(|edge| edge.to_vec()).collect::<Vec<_>>()
        );
        let expected = rim
            .iter()
            .flatten()
            .map(|edge| edge.to_vec())
            .collect::<Vec<_>>();
        movie.poll(tab, time(movie, 10, 1.));
        assert_eq!(tab.movie_visual.highlights, expected);
        movie.poll(tab, time(movie, 11, 0.4));
        let crate::movie_presentation::Selection::Edges(openings) = &movie.selection else {
            panic!("expected selectable slot chamfers on the sketch-based pegboard");
        };
        assert_eq!(openings.len(), 50);
        let chamfer = movie.cues[11];
        let (_, tail) = click_frames(&movie.replay.steps()[11]);
        movie.poll(tab, seconds(chamfer.start + chamfer.action - tail + 8));
        assert!(
            tab.movie_visual
                .click
                .as_ref()
                .is_some_and(|click| click.tool == Tool::Chamfer)
        );
        movie.poll(tab, seconds(chamfer.start + chamfer.action - 1));
        assert!(modeling::edge_treatment::active(tab));
        let finale = movie.finale;
        movie.poll(tab, seconds(finale + ORBIT / 2));
        assert_ne!(tab.camera.yaw, crate::preview::Camera::default().yaw);
        movie.poll(tab, seconds(finale + ORBIT));
        assert_eq!(tab.camera.yaw, crate::preview::Camera::default().yaw);
        assert!(tab.movie_visual.reveal.is_none());
        assert!(tab.model_ui.hidden_bodies.contains("pattern_4"));
    }

    #[test]
    fn sketch_line_replay_places_endpoints_in_authored_order() {
        let source = r#"// scadence-model:1
const sketch_1 = sketch({ drawings: {
    z_first: line({ from: [0, 0], to: [12, 0] }),
    a_second: line({ from: [20, 4], to: [20, 16] }),
} });
"#;
        let mut state = Session::start(source.into(), None).unwrap();
        let movie = state.movie.as_mut().unwrap();
        let tab = state.tabs.active_mut().unwrap();
        let seconds = |frame| frame as f64 / FPS as f64;
        let lead = 2 * TOOL_CLICK_FRAMES;
        movie.poll(tab, 0.);
        assert!(
            tab.movie_visual
                .click
                .as_ref()
                .is_some_and(|click| click.tool == Tool::Sketch)
        );
        movie.poll(tab, seconds(TOOL_CLICK_FRAMES));
        assert!(
            tab.movie_visual
                .click
                .as_ref()
                .is_some_and(|click| click.tool == Tool::Line)
        );
        movie.poll(tab, seconds(lead));
        assert_eq!(tab.movie_visual.dots, [[0., 0., 0.]]);
        assert!(tab.movie_visual.strokes.is_empty());
        movie.poll(tab, seconds(lead + 15));
        assert_eq!(tab.movie_visual.strokes.len(), 1);
        assert!((0. ..12.).contains(&tab.movie_visual.strokes[0][1][0]));
        movie.poll(tab, seconds(lead + 30));
        assert_eq!(
            tab.movie_visual.strokes,
            [vec![[0., 0., 0.], [12., 0., 0.]]]
        );
        assert_eq!(tab.movie_visual.dots.last(), Some(&[20., 4., 0.]));
        movie.poll(tab, seconds(lead + 59));
        assert_eq!(tab.movie_visual.strokes.len(), 2);
        assert_eq!(tab.movie_visual.dots.last(), Some(&[20., 16., 0.]));
    }

    #[test]
    fn rectangle_preview_grows_as_one_shape_from_its_center() {
        let source = include_str!("../../../examples/pegboard-movie.scadence");
        let mut state = Session::start(source.into(), None).unwrap();
        let movie = state.movie.as_mut().unwrap();
        let tab = state.tabs.active_mut().unwrap();
        movie.poll(tab, time(movie, 0, 0.1));
        assert_eq!(tab.movie_visual.dots, [[0., 0., 0.]]);
        assert!(tab.movie_visual.strokes.is_empty());
        movie.poll(tab, time(movie, 0, 0.4));
        let stroke = &tab.movie_visual.strokes[0];
        assert_eq!(stroke.len(), 5);
        assert_eq!(stroke.first(), stroke.last());
        assert_eq!(tab.movie_visual.dots.len(), 2);
        assert!(tab.movie_visual.dots[1][0] < 100.);
        movie.poll(tab, time(movie, 0, 0.82));
        assert_eq!(tab.movie_visual.strokes[0].len(), 5);
        movie.poll(tab, time(movie, 0, 1.));
        assert!(tab.movie_visual.strokes[0].len() > 5);
        assert_eq!(
            tab.movie_visual.sketch_stage.as_deref(),
            Some("Rectangle · Saved corner radius: 6 mm")
        );
    }

    #[test]
    fn fillet_replay_adds_the_authored_edges_one_at_a_time() {
        let source = include_str!("../../../examples/pegboard-finished.scadence");
        let mut state = Session::start(source.into(), None).unwrap();
        let movie = state.movie.as_mut().unwrap();
        let tab = state.tabs.active_mut().unwrap();
        movie.poll(tab, time(movie, 1, 0.36));
        assert_eq!(tab.movie_visual.highlights.len(), 1);
        assert_eq!(movie.committed, 1);
        movie.poll(tab, time(movie, 1, 1.));
        assert_eq!(tab.movie_visual.highlights.len(), 4);
        assert_eq!(movie.committed, 1);
        movie.poll(tab, time(movie, 10, 0.34));
        let crate::movie_presentation::Selection::Edges(rim) = &movie.selection else {
            panic!("expected selectable edges on the original pegboard rim");
        };
        assert_eq!(rim.len(), 8);
        movie.poll(tab, time(movie, 11, 0.4));
        let crate::movie_presentation::Selection::Edges(openings) = &movie.selection else {
            panic!("expected authored slot rims");
        };
        assert_eq!(openings.len(), 50);
        assert!(tab.movie_visual.highlights.len() < openings.iter().map(Vec::len).sum::<usize>());
    }

    #[test]
    fn snapshot_keeps_the_original_file_context() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/pegboard-finished.scadence");
        let snapshot = Snapshot::read(&path).unwrap();
        assert!(snapshot.path.is_absolute());
        assert_eq!(snapshot.source, std::fs::read_to_string(path).unwrap());
    }
}
