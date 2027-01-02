use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use rune::Tx;
use scadence_openscad::{
    Rendered, TrackedRender, TreatmentView, dependency_path, render_model_draft,
    render_model_sketches, render_model_with_history, render_tracked,
};
use scadence_viewport::Mesh;

use crate::{
    modeling::{boolean_tool, edge_treatment, extrude, workspace},
    solid_mesh::Geometry,
    tabs::{RenderRevision, Tab, Tabs},
};

const WAIT: Duration = Duration::from_millis(30);
const DEBOUNCE: f64 = 0.3;
const DRAFT_INTERVAL: f64 = 0.08;

#[derive(Default)]
pub struct Render {
    observed: Option<RenderRevision>,
    due: Option<f64>,
    running: Option<Job>,
    drafts: DraftPacer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DraftJob {
    Extrude(u64),
    Edge(u64),
    Boolean(u64),
}

impl DraftJob {
    fn token(tab: &Tab) -> Option<Self> {
        extrude::preview_token(tab)
            .map(Self::Extrude)
            .or_else(|| edge_treatment::preview_token(tab).map(Self::Edge))
            .or_else(|| boolean_tool::preview_token(tab).map(Self::Boolean))
    }
    fn surface(self, tab: &Tab) -> Option<(&str, bool)> {
        match self {
            Self::Extrude(_) => {
                extrude::preview_body(tab).map(|id| (id, tab.model_ui.filleted_bodies.contains(id)))
            }
            Self::Edge(_) => edge_treatment::preview_body(tab),
            Self::Boolean(_) => None,
        }
    }

    fn publish(self, tab: &mut Tab, result: Result<Rendered, String>, views: RenderViews) {
        match self {
            Self::Extrude(version) => extrude::publish(
                tab,
                version,
                result,
                views.solids.into_values().next(),
                views.solidcraft_draft,
            ),
            Self::Edge(version) => {
                edge_treatment::publish(tab, version, result, views.solids.into_values().next())
            }
            Self::Boolean(version) => boolean_tool::publish(tab, version, result, views.solids),
        }
    }
}

#[derive(Default)]
struct DraftPacer {
    seen: Option<(RenderRevision, DraftJob)>,
    next: f64,
}

impl DraftPacer {
    /// Pass only the newest draft. Do not accumulate work for intermediate values.
    fn admit(&mut self, now: f64, request: (RenderRevision, DraftJob)) -> Result<bool, f64> {
        if self.seen == Some(request) {
            return Ok(false);
        }
        if now < self.next {
            return Err(self.next);
        }
        self.seen = Some(request);
        self.next = now + DRAFT_INTERVAL;
        Ok(true)
    }
}

struct Job {
    revision: RenderRevision,
    draft: Option<DraftJob>,
    sketch_only: bool,
    receiver: Receiver<(TrackedRender, RenderViews)>,
    saved_paths: BTreeSet<PathBuf>,
}

pub(crate) type SolidTopology = BTreeMap<String, Arc<Geometry>>;

pub struct DraftMesh {
    pub mesh: Arc<Mesh>,
    pub geometry: Arc<Geometry>,
}
type TreatmentTopology = BTreeMap<String, Vec<TreatmentSurface>>;

#[derive(Default)]
struct RenderViews {
    solids: SolidTopology,
    solidcraft_draft: Option<crate::solidcraft::PreviewEngine>,
    face_identity: Option<String>,
}

pub struct TreatmentSurface {
    pub binding: String,
    pub rim: bool,
    pub slot_drawing: Option<String>,
    pub before: Arc<crate::solid_mesh::SurfaceProbe>,
    pub after: Arc<crate::solid_mesh::SurfaceProbe>,
}

fn treatment_surfaces(views: Vec<TreatmentView>) -> TreatmentTopology {
    let mut probes = BTreeMap::new();
    let mut topology = TreatmentTopology::new();
    for view in views {
        let mut probe = |mesh: &Arc<Mesh>| {
            probes
                .entry(Arc::as_ptr(mesh))
                .or_insert_with(|| Arc::new(crate::solid_mesh::SurfaceProbe::new(mesh)))
                .clone()
        };
        topology
            .entry(view.body)
            .or_default()
            .push(TreatmentSurface {
                binding: view.binding,
                rim: view.rim,
                slot_drawing: view.slot_drawing,
                before: probe(&view.before),
                after: probe(&view.after),
            });
    }
    topology
}

#[derive(Default)]
pub struct PreviewResult {
    pub latest: Option<(RenderRevision, Arc<Mesh>)>,
    pub message: String,
    pub failed: bool,
    pub stale_bodies: bool,
    pub deferred_solids: bool,
    pub sketch_error: Option<String>,
    pub dependencies: BTreeSet<PathBuf>,
    pub outline: Vec<scadence_openscad::SketchOutline>,
    pub step_issues: std::collections::BTreeMap<String, scadence_openscad::StepIssue>,
    pub sketch_revision: Option<RenderRevision>,
    pub bodies: Vec<(String, Arc<Mesh>)>,
    pub solids: SolidTopology,
    face_identity: Option<String>,
    pub sketch_walls: BTreeMap<String, Vec<scadence_openscad::model::SketchWall>>,
    pub slot_rims: BTreeMap<String, Vec<scadence_openscad::model::SlotRim>>,
    pub move_slots: BTreeMap<String, Vec<scadence_openscad::model::MoveSlot>>,
    pub straight_seams: BTreeMap<String, Vec<scadence_openscad::model::StraightSeam>>,
}

impl Render {
    pub fn committed_busy(&self) -> bool {
        self.due.is_some() || self.running.as_ref().is_some_and(|job| job.draft.is_none())
    }

    pub fn request(&mut self, tabs: &Tabs, tx: &mut Tx) {
        self.observed = tabs.revision();
        self.due = self.observed.map(|_| 0.0);
        tx.wake_after(Duration::ZERO);
    }

    pub fn file_saved(&mut self, path: &Path, tabs: &mut Tabs, tx: &mut Tx) {
        let path = dependency_path(path);
        if tabs.invalidate_dependency(&path) {
            self.request(tabs, tx);
        }
        if let Some(job) = &mut self.running {
            job.saved_paths.insert(path);
        }
    }

    pub fn poll(&mut self, tabs: &mut Tabs, now: f64, tx: &mut Tx) -> bool {
        if let Some(tab) = tabs.active_mut() {
            extrude::refresh(tab);
            edge_treatment::refresh(tab);
        }
        let revision = tabs.revision();
        let sketching = tabs.active().is_some_and(workspace::editing);
        let changed = self.observed != revision;
        if changed {
            self.due = revision.map(|(tab, (generation, _), _, _)| {
                let same_document =
                    self.observed
                        .is_some_and(|(previous, (previous_generation, _), _, _)| {
                            (previous, previous_generation) == (tab, generation)
                        });
                now + if same_document && !sketching {
                    DEBOUNCE
                } else {
                    0.0
                }
            });
            self.observed = revision;
        }
        if !sketching
            && tabs.active().is_some_and(|tab| tab.preview.deferred_solids)
            && !self.running.as_ref().is_some_and(|job| {
                Some(job.revision) == revision && job.draft.is_none() && !job.sketch_only
            })
        {
            self.due = Some(now);
        }
        let mut redraw = changed;
        if let Some(job) = &self.running {
            let requested = job.revision;
            let draft = job.draft;
            let sketch_only = job.sketch_only;
            let (output, views) = match job.receiver.try_recv() {
                Ok(output) => output,
                Err(TryRecvError::Disconnected) => (
                    TrackedRender {
                        result: Err("The rendering worker stopped.".into()),
                        dependencies: BTreeSet::new(),
                    },
                    RenderViews::default(),
                ),
                Err(TryRecvError::Empty) => {
                    tx.wake_after(WAIT);
                    return redraw;
                }
            };
            let saved_dependency = !job.saved_paths.is_disjoint(&output.dependencies);
            self.running = None;
            if let Some(version) = draft {
                if saved_dependency {
                    self.drafts.seen = None;
                } else if let Some(tab) = tabs.active_mut()
                    && tab.render_revision() == requested
                {
                    version.publish(tab, output.result, views);
                }
            } else if let Some(tab) = tabs.get_mut(requested.0)
                && tab.render_revision() == requested
            {
                if saved_dependency {
                    // A first render can discover a dependency after it was saved.
                    tab.preview.dependencies.extend(output.dependencies);
                    if revision == Some(requested) {
                        self.due = Some(now);
                    }
                } else if sketch_only {
                    tab.preview.dependencies.extend(output.dependencies);
                    tab.preview.finish_sketches(requested, output.result);
                } else {
                    if output.result.is_ok() {
                        tab.preview.dependencies = output.dependencies;
                    } else {
                        tab.preview.dependencies.extend(output.dependencies);
                    }
                    let succeeded = output.result.is_ok();
                    tab.preview.finish(requested, output.result);
                    if succeeded {
                        let same_identity = views.face_identity.is_some()
                            && views.face_identity == tab.preview.face_identity;
                        tab.preview.face_identity = views.face_identity;
                        let previous = std::mem::replace(&mut tab.preview.solids, views.solids);
                        crate::modeling::solid_selection::preview_replaced(
                            tab,
                            same_identity.then_some(&previous),
                        );
                    }
                    if tab.document.is_model()
                        && tab.camera.framing.is_none()
                        && extrude::current(tab).is_none()
                        && let Some((_, mesh)) = &tab.preview.latest
                    {
                        tab.camera.framing = Some(crate::preview::bounds(mesh));
                    }
                }
            }
            redraw = true;
        }
        if let (Some(due), Some(revision), Some(tab)) = (self.due, revision, tabs.active_mut()) {
            if now < due {
                tx.wake_at(due);
            } else {
                self.due = None;
                self.start(tab, revision, None, tx);
                redraw = true;
            }
        }
        if self.running.is_none()
            && self.due.is_none()
            && let Some(tab) = tabs.active_mut()
            && let Some(version) = DraftJob::token(tab)
        {
            let revision = tab.render_revision();
            match self.drafts.admit(now, (revision, version)) {
                Ok(true) => {
                    self.start(tab, revision, Some(version), tx);
                    redraw = true;
                }
                Ok(false) => {}
                Err(when) => tx.wake_at(when),
            }
        }
        redraw
    }

    fn start(
        &mut self,
        tab: &mut Tab,
        revision: RenderRevision,
        draft: Option<DraftJob>,
        tx: &mut Tx,
    ) {
        let model = tab.document.is_model();
        if !model && !tab.document.is_scad() {
            tab.preview = PreviewResult::default();
            return;
        }
        let mut boolean_ids = Vec::new();
        let source = match draft {
            Some(DraftJob::Boolean(_)) => boolean_tool::candidate(tab).map(|(source, ids)| {
                boolean_ids = ids;
                source
            }),
            Some(DraftJob::Extrude(_)) => extrude::candidate(tab),
            Some(DraftJob::Edge(_)) => edge_treatment::candidate(tab),
            None => Some(tab.document.edit.text.clone()),
        };
        let Some(source) = source else {
            return;
        };
        let sketch_only = model && draft.is_none() && workspace::editing(tab);
        if sketch_only {
            tab.preview.deferred_solids = true;
        }
        let probe = if matches!(draft, Some(DraftJob::Extrude(_))) {
            extrude::overlap_probe(tab)
        } else {
            None
        };
        let solidcraft_body = if matches!(draft, Some(DraftJob::Extrude(_))) {
            extrude::solidcraft_draft_body(tab).map(str::to_owned)
        } else {
            None
        };
        let capture = match draft {
            None => true,
            Some(DraftJob::Extrude(_)) => extrude::moving(tab),
            Some(DraftJob::Edge(_)) => edge_treatment::edited_binding(tab).is_some(),
            Some(DraftJob::Boolean(_)) => false,
        };
        let path = tab.document.path().map(std::path::Path::to_owned);
        let use_disk_cache = path.is_some()
            && !tab.document.is_dirty()
            && !sketch_only
            && draft.is_none()
            && !crate::solidcraft::strict_requested();
        let overrides = tab.customize.overrides();
        let draft_surface = draft
            .and_then(|job| job.surface(tab))
            .map(|(id, rounded)| (id.to_owned(), rounded));
        let filleted_bodies = tab.model_ui.filleted_bodies.clone();
        let finished_cap_bodies = tab.model_ui.finished_cap_bodies.clone();
        let (send, receive) = mpsc::channel();
        match std::thread::Builder::new()
            .name("scadence-render".into())
            .spawn(move || {
                let direct = (model && crate::solidcraft::preferred()).then(|| {
                    crate::solidcraft::model_preview(
                        &source,
                        draft.is_some(),
                        probe.as_deref(),
                        sketch_only,
                        crate::solidcraft::evaluation_budget(draft.is_some()),
                        use_disk_cache,
                    )
                });
                let (mut output, mut face_names, face_identity, solidcraft_draft) = match direct {
                    Some(Ok(direct)) => (
                        direct.output,
                        direct.face_names,
                        Some(direct.identity),
                        direct.draft_engine,
                    ),
                    Some(Err(error)) => {
                        let error = crate::solidcraft::model_error(error);
                        #[cfg(feature = "solidcraft")]
                        let repairable = if draft.is_none() && !sketch_only {
                            crate::solidcraft::repairable_preview(&source, &error)
                        } else {
                            None
                        };
                        #[cfg(not(feature = "solidcraft"))]
                        let repairable = None;
                        (
                            TrackedRender {
                                result: repairable.ok_or(error),
                                dependencies: BTreeSet::new(),
                            },
                            BTreeMap::new(),
                            None,
                            None,
                        )
                    }
                    None => {
                        let mut output = if sketch_only {
                            render_model_sketches(&source, path.as_deref())
                        } else if model && capture {
                            render_model_with_history(&source, path.as_deref())
                        } else if model {
                            render_model_draft(&source, path.as_deref(), probe.as_deref())
                        } else {
                            render_tracked(&source, path.as_deref(), &overrides)
                        };
                        let mut solidcraft_draft = None;
                        if model
                            && !sketch_only
                            && let Ok(rendered) = &mut output.result
                        {
                            if draft.is_none() {
                                crate::solidcraft::preview(&source, rendered);
                            } else if let Some(id) = solidcraft_body {
                                solidcraft_draft =
                                    crate::solidcraft::extrude_draft(&source, rendered, &id);
                            }
                        }
                        (output, BTreeMap::new(), None, solidcraft_draft)
                    }
                };
                let treatments = output
                    .result
                    .as_mut()
                    .ok()
                    .map(|r| treatment_surfaces(std::mem::take(&mut r.treatment_views)))
                    .unwrap_or_default();
                let solids = if model {
                    output.result.as_ref().map_or_else(
                        |_| SolidTopology::new(),
                        |rendered| {
                            rendered
                                .bodies
                                .iter()
                                .filter(|(id, _)| {
                                    draft.is_none()
                                        || boolean_ids.contains(id)
                                        || draft_surface
                                            .as_ref()
                                            .is_some_and(|(target, _)| target == id)
                                })
                                .map(|(id, mesh)| {
                                    let mut geometry = Geometry::with_treatments(
                                        mesh,
                                        draft_surface.as_ref().map_or_else(
                                            || filleted_bodies.contains(id),
                                            |(_, rounded)| *rounded,
                                        ),
                                        finished_cap_bodies.contains(id),
                                        treatments.get(id).map_or(&[], Vec::as_slice),
                                        rendered.move_slots.get(id).map_or(&[], Vec::as_slice),
                                        rendered.sketch_walls.get(id).map_or(&[], Vec::as_slice),
                                    );
                                    if let Some(names) = face_names.remove(id) {
                                        geometry.bind_native_faces(&names);
                                    }
                                    (id.clone(), Arc::new(geometry))
                                })
                                .collect()
                        },
                    )
                } else {
                    SolidTopology::new()
                };
                let _ = send.send((
                    output,
                    RenderViews {
                        solids,
                        solidcraft_draft,
                        face_identity,
                    },
                ));
            }) {
            Ok(_) => {
                self.running = Some(Job {
                    revision,
                    draft,
                    sketch_only,
                    receiver: receive,
                    saved_paths: BTreeSet::new(),
                });
                tx.wake_after(WAIT);
            }
            Err(error) => {
                if let Some(version) = draft {
                    version.publish(tab, Err(error.to_string()), RenderViews::default());
                } else if sketch_only {
                    tab.preview
                        .finish_sketches(revision, Err(error.to_string()));
                } else {
                    tab.preview.finish(revision, Err(error.to_string()));
                }
            }
        }
    }
}

impl PreviewResult {
    pub fn has_history_error(&self) -> bool {
        self.failed || !self.step_issues.is_empty()
    }

    pub(super) fn show_replay(
        &mut self,
        revision: RenderRevision,
        rendered: Rendered,
        filleted: &BTreeSet<String>,
        finished_caps: &BTreeSet<String>,
    ) {
        self.face_identity = None;
        self.solids = rendered
            .bodies
            .iter()
            .map(|(id, mesh)| {
                let geometry = Geometry::with_treatments(
                    mesh,
                    filleted.contains(id),
                    finished_caps.contains(id),
                    &[],
                    rendered.move_slots.get(id).map_or(&[], Vec::as_slice),
                    rendered.sketch_walls.get(id).map_or(&[], Vec::as_slice),
                );
                (id.clone(), Arc::new(geometry))
            })
            .collect();
        self.finish(revision, Ok(rendered));
    }

    fn finish_sketches(&mut self, revision: RenderRevision, result: Result<Rendered, String>) {
        match result {
            Ok(rendered) => {
                for sketch in &self.outline {
                    self.step_issues.remove(&sketch.id);
                }
                self.step_issues.extend(rendered.step_issues);
                self.outline = rendered.outline;
                self.sketch_revision = Some(revision);
                self.sketch_error = None;
            }
            Err(error) => self.sketch_error = Some(error),
        }
    }

    fn finish(&mut self, revision: RenderRevision, result: Result<Rendered, String>) {
        self.deferred_solids = false;
        self.sketch_error = None;
        self.failed = result.is_err();
        self.message = match result {
            Ok(Rendered {
                mesh,
                diagnostics,
                outline,
                bodies,
                step_issues,
                sketch_walls,
                slot_rims,
                move_slots,
                straight_seams,
                failed_bodies,
                ..
            }) => {
                self.outline = outline;
                self.sketch_walls = sketch_walls;
                self.slot_rims = slot_rims;
                self.move_slots = move_slots;
                self.straight_seams = straight_seams;
                self.sketch_revision = Some(revision);
                self.step_issues = step_issues;
                let previous = std::mem::take(&mut self.bodies);
                self.bodies = bodies
                    .into_iter()
                    .map(|(id, mesh)| (id, Arc::new(mesh)))
                    .collect();
                self.stale_bodies = false;
                for (id, mesh) in previous {
                    if failed_bodies.contains(&id)
                        && !self.bodies.iter().any(|(fresh, _)| fresh == &id)
                    {
                        // This is display-only, with no selection geometry in the new render.
                        self.bodies.push((id, mesh));
                        self.stale_bodies = true;
                    }
                }
                let count = mesh.triangle_count();
                if count != 0 || !self.stale_bodies {
                    self.latest = (count != 0).then(|| (revision, Arc::new(mesh)));
                }
                let mut message = if count == 0 {
                    "No geometry to preview".to_owned()
                } else {
                    format!("Rendered {count} triangles")
                };
                for issue in self.step_issues.values() {
                    message.push('\n');
                    message.push_str(&issue.message);
                }
                if !diagnostics.is_empty() {
                    message.push('\n');
                    message.push_str(&diagnostics);
                }
                message
            }
            Err(error) => format!("Render failed: {error}"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_failure_retains_the_affected_body_but_refreshes_the_other_body() {
        let bracket = include_str!("../../../examples/constrained-bracket.scadence");
        let render = |bracket, size| {
            scadence_openscad::render_model(
                &format!("{bracket}\nconst other = box({{ at:[0,0,0], size:[{size},2,2] }});"),
                None,
            )
            .result
        };
        let mut preview = PreviewResult::default();
        preview.finish((1, (0, 0), 0, 0), render(bracket, 2));
        let old_body = preview
            .bodies
            .iter()
            .find(|(id, _)| id == "solid")
            .unwrap()
            .1
            .clone();
        let conflict=bracket.replace("    radius: radius", "    impossible: offsetX({refs:[\"right.from\",\"h2.center\"],value:-13}),\n    radius: radius");
        preview.finish((1, (0, 1), 0, 0), render(&conflict, 4));
        assert!(preview.stale_bodies);
        assert!(preview.step_issues["solid"].blocked);
        assert!(
            preview
                .bodies
                .iter()
                .any(|(id, mesh)| id == "solid" && Arc::ptr_eq(mesh, &old_body))
        );
        assert!(
            preview
                .bodies
                .iter()
                .any(|(id, mesh)| id == "other" && mesh.positions.iter().any(|p| p[0] == 4.))
        );
        preview.finish((1, (0, 2), 0, 0), render(bracket, 4));
        assert!(!preview.stale_bodies && preview.step_issues.is_empty());
        assert!(
            preview
                .bodies
                .iter()
                .any(|(id, mesh)| id == "solid" && !Arc::ptr_eq(mesh, &old_body))
        );
    }

    #[test]
    fn draft_work_does_not_change_the_committed_render_status() {
        let (_sender, receiver) = mpsc::channel();
        let mut render = Render {
            running: Some(Job {
                revision: (1, (0, 0), 0, 0),
                draft: Some(DraftJob::Edge(7)),
                sketch_only: false,
                receiver,
                saved_paths: BTreeSet::new(),
            }),
            ..Default::default()
        };
        assert!(!render.committed_busy());
        render.running.as_mut().unwrap().draft = None;
        assert!(render.committed_busy());
    }

    #[test]
    fn draft_pacing_coalesces_intermediate_edits_and_never_reschedules_an_unchanged_value() {
        let mut pacer = DraftPacer::default();
        let request = |version| ((1, (0, 0), 0, 0), DraftJob::Extrude(version));
        assert_eq!(pacer.admit(0., request(1)), Ok(true));
        for version in 2..12 {
            assert_eq!(
                pacer.admit(f64::from(version as u32) * 0.005, request(version)),
                Err(DRAFT_INTERVAL)
            );
        }
        assert_eq!(pacer.admit(DRAFT_INTERVAL, request(12)), Ok(true));
        assert_eq!(pacer.admit(1., request(12)), Ok(false));
        assert_eq!(pacer.admit(1., request(13)), Ok(true));
    }

    #[test]
    fn keeps_the_last_good_body_during_a_step_failure_and_clears_it_on_success() {
        let source = include_str!("../../../examples/chamfer-box.scadence");
        let invalid = source.replace("width = 30", "width = 1");
        let mut preview = PreviewResult::default();
        preview.finish(
            (1, (0, 0), 0, 0),
            scadence_openscad::render_model(source, None).result,
        );
        let old = preview.bodies[0].1.clone();
        preview.finish(
            (1, (0, 1), 0, 0),
            scadence_openscad::render_model(&invalid, None).result,
        );
        assert!(preview.stale_bodies && preview.has_history_error());
        assert!(Arc::ptr_eq(&preview.bodies[0].1, &old));
        preview.finish(
            (1, (0, 1), 0, 0),
            scadence_openscad::render_model(source, None).result,
        );
        assert!(!preview.stale_bodies && !preview.has_history_error());
        assert!(!Arc::ptr_eq(&preview.bodies[0].1, &old));
    }
}
