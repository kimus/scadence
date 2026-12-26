use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use rune::Tx;
use scadence_openscad::{
    Rendered, TrackedRender, TreatmentView, dependency_path, render_model_draft,
    render_model_with_history, render_tracked,
};
use scadence_viewport::Mesh;

use crate::{
    modeling::{edge_treatment, extrude},
    tabs::{RenderRevision, Tab, Tabs},
};

const WAIT: Duration = Duration::from_millis(30);
const DEBOUNCE: f64 = 0.3;

#[derive(Default)]
pub struct Render {
    observed: Option<RenderRevision>,
    due: Option<f64>,
    running: Option<Job>,
    seen_draft: Option<(RenderRevision, DraftJob)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DraftJob {
    Extrude(u64),
    Edge(u64),
}

impl DraftJob {
    fn token(tab: &Tab) -> Option<Self> {
        extrude::preview_token(tab)
            .map(Self::Extrude)
            .or_else(|| edge_treatment::preview_token(tab).map(Self::Edge))
    }
    fn publish(self, tab: &mut Tab, result: Result<Rendered, String>) {
        match self {
            Self::Extrude(version) => extrude::publish(tab, version, result),
            Self::Edge(version) => edge_treatment::publish(tab, version, result),
        }
    }
}

struct Job {
    revision: RenderRevision,
    draft: Option<DraftJob>,
    receiver: Receiver<(TrackedRender, RenderViews)>,
    saved_paths: BTreeSet<PathBuf>,
}

type SolidTopology = BTreeMap<String, Arc<crate::solid_mesh::Geometry>>;
type TreatmentTopology = BTreeMap<String, Vec<TreatmentSurface>>;

#[derive(Default)]
struct RenderViews {
    solids: SolidTopology,
    treatments: TreatmentTopology,
}

pub struct TreatmentSurface {
    pub binding: String,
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
    pub stale_constraints: bool,
    pub dependencies: BTreeSet<PathBuf>,
    pub outline: Vec<scadence_openscad::SketchOutline>,
    pub step_issues: std::collections::BTreeMap<String, scadence_openscad::StepIssue>,
    pub sketch_revision: Option<RenderRevision>,
    pub bodies: Vec<(String, Arc<Mesh>)>,
    pub solids: SolidTopology,
    pub treatments: TreatmentTopology,
    pub sketch_walls: BTreeMap<String, Vec<scadence_openscad::model::SketchWall>>,
    pub slot_rims: BTreeMap<String, Vec<scadence_openscad::model::SlotRim>>,
    pub straight_seams: BTreeMap<String, Vec<scadence_openscad::model::StraightSeam>>,
}

impl Render {
    pub fn busy(&self) -> bool {
        self.running.is_some() || self.due.is_some()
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
        let changed = self.observed != revision;
        if changed {
            self.due = revision.map(|(tab, (generation, _), _, _)| {
                let same_document =
                    self.observed
                        .is_some_and(|(previous, (previous_generation, _), _, _)| {
                            (previous, previous_generation) == (tab, generation)
                        });
                now + if same_document { DEBOUNCE } else { 0.0 }
            });
            self.observed = revision;
        }
        let mut redraw = changed;
        if let Some(job) = &self.running {
            let requested = job.revision;
            let draft = job.draft;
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
                    self.seen_draft = None;
                } else if let Some(tab) = tabs.active_mut()
                    && tab.render_revision() == requested
                {
                    version.publish(tab, output.result);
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
                } else {
                    if output.result.is_ok() {
                        tab.preview.dependencies = output.dependencies;
                    } else {
                        tab.preview.dependencies.extend(output.dependencies);
                    }
                    let succeeded = output.result.is_ok();
                    tab.preview.finish(requested, output.result);
                    if succeeded {
                        tab.preview.solids = views.solids;
                        tab.preview.treatments = views.treatments;
                        crate::modeling::solid_selection::preview_replaced(tab);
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
            && self.seen_draft != Some((tab.render_revision(), version))
        {
            let revision = tab.render_revision();
            self.seen_draft = Some((revision, version));
            self.start(tab, revision, Some(version), tx);
            redraw = true;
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
        let source = match draft {
            Some(DraftJob::Extrude(_)) => extrude::candidate(tab),
            Some(DraftJob::Edge(_)) => edge_treatment::candidate(tab),
            None => Some(tab.document.edit.text.clone()),
        };
        let Some(source) = source else {
            return;
        };
        let probe = if matches!(draft, Some(DraftJob::Extrude(_))) {
            extrude::overlap_probe(tab)
        } else {
            None
        };
        let path = tab.document.path().map(std::path::Path::to_owned);
        let overrides = tab.customize.overrides();
        let filleted_bodies = tab.model_ui.filleted_bodies.clone();
        let (send, receive) = mpsc::channel();
        match std::thread::Builder::new()
            .name("openrscad-render".into())
            .spawn(move || {
                let mut output = if model && draft.is_none() {
                    render_model_with_history(&source, path.as_deref())
                } else if model {
                    render_model_draft(&source, path.as_deref(), probe.as_deref())
                } else {
                    render_tracked(&source, path.as_deref(), &overrides)
                };
                let solids = if model && draft.is_none() {
                    output.result.as_ref().map_or_else(
                        |_| SolidTopology::new(),
                        |rendered| {
                            rendered
                                .bodies
                                .iter()
                                .map(|(id, mesh)| {
                                    (
                                        id.clone(),
                                        Arc::new(crate::solid_mesh::Geometry::new(
                                            mesh,
                                            filleted_bodies.contains(id),
                                        )),
                                    )
                                })
                                .collect()
                        },
                    )
                } else {
                    SolidTopology::new()
                };
                let treatments = output
                    .result
                    .as_mut()
                    .ok()
                    .map(|r| treatment_surfaces(std::mem::take(&mut r.treatment_views)))
                    .unwrap_or_default();
                let _ = send.send((output, RenderViews { solids, treatments }));
            }) {
            Ok(_) => {
                self.running = Some(Job {
                    revision,
                    draft,
                    receiver: receive,
                    saved_paths: BTreeSet::new(),
                });
                tx.wake_after(WAIT);
            }
            Err(error) => {
                if let Some(version) = draft {
                    version.publish(tab, Err(error.to_string()));
                } else {
                    tab.preview.finish(revision, Err(error.to_string()));
                }
            }
        }
    }
}

impl PreviewResult {
    fn finish(&mut self, revision: RenderRevision, result: Result<Rendered, String>) {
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
                straight_seams,
                constraint_blocked_bodies,
                ..
            }) => {
                self.outline = outline;
                self.sketch_walls = sketch_walls;
                self.slot_rims = slot_rims;
                self.straight_seams = straight_seams;
                self.sketch_revision = Some(revision);
                self.step_issues = step_issues;
                let stale = std::mem::take(&mut self.bodies);
                self.bodies = bodies
                    .into_iter()
                    .map(|(id, mesh)| (id, Arc::new(mesh)))
                    .collect();
                self.stale_constraints = false;
                for (id, mesh) in stale {
                    if constraint_blocked_bodies.contains(&id)
                        && !self.bodies.iter().any(|(fresh, _)| fresh == &id)
                    {
                        // This remains display-only: the new render has no pick topology for this body.
                        self.bodies.push((id, mesh));
                        self.stale_constraints = true;
                    }
                }
                let count = mesh.triangle_count();
                if !self.stale_constraints || count != 0 {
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
        assert!(preview.stale_constraints);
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
        assert!(!preview.stale_constraints && preview.step_issues.is_empty());
        assert!(
            preview
                .bodies
                .iter()
                .any(|(id, mesh)| id == "solid" && !Arc::ptr_eq(mesh, &old_body))
        );
    }
}
