#![forbid(unsafe_code)]

mod customize;
mod document;
mod export;
mod files;
mod modeling;
mod movie;
mod movie_presentation;
mod preview;
mod render;
mod solid_mesh;
mod solidcraft;
#[cfg(feature = "solidcraft")]
mod studio;
#[cfg(feature = "solidcraft")]
mod studio_backend;
mod tabs;
mod view_cube;
mod welcome;

use rune::tok::{self, type_};
use rune::{AppSpec, Cx, El, Shape, Tx, canvas, col, el, row, text};
use rune_kit_core::syntax::{Highlight, Paint, Syntax};
use rune_kit_core::{CodeEditor, IconButton, Kit, SplitPane};
use scadence_language::highlight::{Token, highlight_scad};

const TITLEBAR_HEIGHT: f32 = 36.0;

#[derive(Default)]
struct State {
    tabs: tabs::Tabs,
    startup_file: Option<std::path::PathBuf>,
    movie: Option<movie::Session>,
    movie_desktop: movie::Desktop,
    export_desktop: export::Desktop,
    #[cfg(feature = "solidcraft")]
    studio: Option<studio::Session>,
    #[cfg(feature = "solidcraft")]
    studio_resolution_select: rune_kit_core::SelectState,
    #[cfg(feature = "solidcraft")]
    studio_waker: Option<rune::Waker>,
    file_menu: files::MenuState,
    items_closed: bool,
    project_tab: bool,
    close_prompt: Option<tabs::TabId>,
    file_error: Option<String>,
    project: scadence_workspace::Project,
    window_title: String,
    render: render::Render,
    cube_hover: Option<view_cube::Target>,
    editor_split: Option<f32>,
    render_log_open: bool,
}

fn poll_render(state: &mut State, now: f64, tx: &mut Tx) -> bool {
    if let Some(path) = state.startup_file.take() {
        files::open_path(state, path, tx);
        return true;
    }
    if state.window_title.is_empty() {
        files::sync_title(state, tx);
    }
    if let Some(movie) = &mut state.movie {
        return state
            .tabs
            .active_mut()
            .is_some_and(|tab| movie.poll(tab, now));
    }
    state.file_menu.poll(&state.tabs);
    let movie_changed = movie::poll_desktop(state, tx);
    let export_changed = export::poll_desktop(state, tx);
    let ui_changed = state.tabs.active_mut().is_some_and(|tab| {
        if tab.document.is_model() {
            let guides = modeling::workspace::poll_guides(tab, now, tx);
            modeling::sync_visibility(tab) || guides
        } else {
            tab.document.is_scad()
                && tab
                    .customize
                    .sync(&tab.document.edit.text, tab.document.revision())
        }
    });
    #[cfg(feature = "solidcraft")]
    let studio_changed = studio::poll(state, tx);
    #[cfg(not(feature = "solidcraft"))]
    let studio_changed = false;
    state.render.poll(&mut state.tabs, now, tx)
        || ui_changed
        || movie_changed
        || export_changed
        || studio_changed
}

fn highlight(source: &str, comment_color: rune::Color) -> Vec<Highlight> {
    highlight_scad(source)
        .into_iter()
        .map(|(range, token)| {
            let syntax = match token {
                Token::Comment => return (range, Paint::Color(comment_color)),
                Token::Function => Syntax::Function,
                Token::Keyword => Syntax::Keyword,
                Token::Number => Syntax::Number,
                Token::Operator => Syntax::Operator,
                Token::Punctuation => Syntax::Punctuation,
                Token::String => Syntax::String,
            };
            (range, syntax.into())
        })
        .collect()
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let theme = tok::theme(true);
    let kit = Kit::neutral(true);
    let mut body = row().w_full().min_h(0.0).grow(1.0).gap(1.0);
    body = body.child(match state.tabs.active() {
        Some(tab) => editor_and_preview(state, tab, cx, &kit),
        None if state.project.root().is_some() => col()
            .key("project-empty")
            .grow(1.0)
            .h_full()
            .center()
            .child(
                text("Select a file from the project tree.")
                    .font(type_::BODY)
                    .color(theme.text_secondary),
            ),
        None => welcome::view(state, &kit),
    });
    if state.tabs.active().is_none() && state.project.root().is_some() {
        body = body.child(files::non_model_navigator(state, &kit));
    }

    let body = col()
        .w_full()
        .h_full()
        .fill(theme.bg)
        .on_key_preview(tool_key)
        .child(
            row()
                .w_full()
                .h(TITLEBAR_HEIGHT)
                .items_center()
                .px(cx.chrome_insets().leading + 16.0)
                .window_drag()
                .fill(theme.control_off)
                .child(
                    text(files::title(state))
                        .truncate_fade()
                        .key("app-title")
                        .font(type_::TITLE)
                        .color(theme.text),
                ),
        )
        .children(movie::status(state, &kit))
        .children(export::status(state, &kit))
        .children(files::error_banner(state, &kit))
        .child(body);
    #[cfg(feature = "solidcraft")]
    let body = body.children(studio::layers(state, &kit));
    #[cfg(feature = "solidcraft")]
    if state.studio.is_some() {
        return body;
    }
    modeling::item_menu(state.tabs.active(), &kit, body)
}

fn source_editor(tab: &tabs::Tab, cx: &mut Cx<State>, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let editor_height = cx
        .layout_size("editor-slot")
        .map_or_else(|| cx.window_size().1 - 100.0, |[_, height]| height)
        .max(34.0);
    let id = tab.id;
    let scad = tab.document.is_scad();
    let model = tab.document.is_model();
    let source = CodeEditor::new(&tab.document.edit)
        .key("source-editor")
        .label(if model {
            "Scadence Script"
        } else if scad {
            "OpenSCAD source"
        } else {
            "Text file"
        })
        .height(editor_height)
        .plain()
        .scroll_bar(true)
        .on_edit_opt(move |state: &mut State| {
            state.tabs.get_mut(id).map(|tab| &mut tab.document.edit)
        })
        .on_change(move |state: &mut State, tx: &mut Tx| {
            if let Some(tab) = state.tabs.get_mut(id) {
                modeling::workspace::discard_draft(tab);
            }
            files::sync_title(state, tx);
        });
    let source = if model {
        source.language("javascript")
    } else if scad {
        let comment = theme.text_secondary;
        source
            .language("openscad")
            .highlight_with(move |_, source| highlight(source, comment))
    } else {
        source
    };
    col()
        .key("editor-slot")
        .h_full()
        .min_h(0.0)
        .grow(1.0)
        .fill(kit.c.layer_01)
        .radius(6.0)
        .border(
            1.0,
            if tab.document.edit.focused {
                kit.c.border_focus
            } else {
                kit.c.border_base
            },
        )
        .clip_rounded(6.0)
        .child(
            col()
                .key(format!("editor-{id}"))
                .w_full()
                .child(source.build(kit).w_full())
                .on_mount(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get(id) {
                        let [x, y] = tab.scroll;
                        tx.scroll_to_instant(files::SCROLL_X, x, 0.0);
                        tx.scroll_to_instant(files::SCROLL_Y, 0.0, y);
                    }
                }),
        )
}

fn editor_and_preview(state: &State, tab: &tabs::Tab, cx: &mut Cx<State>, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let model = tab.document.is_model();
    let scad = tab.document.is_scad();
    #[cfg(feature = "solidcraft")]
    let studio = state
        .studio
        .as_ref()
        .map(|_| studio::workspace(state, tab, kit));
    #[cfg(not(feature = "solidcraft"))]
    let studio: Option<El> = None;
    let content = if let Some(studio) = studio {
        studio
    } else if model && !tab.show_model_code {
        preview_pane(state, tab, kit, cx)
    } else if scad || model {
        SplitPane::horizontal(
            state.editor_split.unwrap_or(1.0 / 3.0),
            source_editor(tab, cx, kit),
            preview_pane(state, tab, kit, cx),
        )
        .key("scad-split")
        .handle_key("code-preview-divider")
        .label("Resize code and preview")
        .min_sizes(180.0, 180.0)
        .divider_width(6.0)
        .tab_stop(true)
        .on_change(|state: &mut State, ratio| state.editor_split = Some(ratio))
        .build(kit)
    } else {
        source_editor(tab, cx, kit)
    };
    let mut content = col().h(0.0).min_h(0.0).grow(1.0).child(content);
    if !model {
        content = content.child(files::non_model_navigator(state, kit));
    }
    col()
        .h_full()
        .min_w(0.0)
        .gap(8.0)
        .padding(12.0)
        .fill(theme.bg)
        .grow(1.0)
        .child(files::tab_strip(state, kit))
        .child(content)
}

fn preview_log_overlay(state: &State, tab: &tabs::Tab, kit: &Kit, viewport_width: f32) -> El {
    let theme = tok::theme(true);
    let stale = tab.preview.latest.as_ref().is_some_and(|(revision, _)| {
        *revision != tab.render_revision() || tab.preview.failed || tab.preview.stale_bodies
    });
    let open = state.render_log_open;
    let status = if state.render.committed_busy() {
        "Rendering…"
    } else if tab.preview.sketch_error.is_some() {
        "Sketch preview failed"
    } else if tab.preview.deferred_solids {
        "Sketch updated · solids rebuild on exit"
    } else if tab.preview.failed {
        "Render failed"
    } else {
        tab.preview.message.lines().next().unwrap_or_default()
    };
    let label = if open {
        "Hide render log"
    } else {
        "Show render log"
    };
    let toggle = IconButton::from_el_with(|ink| {
        let mut shape = Shape::new();
        for (y, right) in [(4.0, 15.0), (9.0, 15.0), (14.0, 11.0)] {
            shape = shape.stroke(vec![[3.0, y], [right, y]], 1.5, ink);
        }
        canvas(shape).size(18.0, 18.0).inert()
    })
    .label(label)
    .help(label)
    .expanded(open)
    .side(30.0)
    .on_press(|state: &mut State| state.render_log_open = !state.render_log_open)
    .build(kit)
    .key("render-log-toggle");
    let mut bar = row().items_center().gap(6.0).child(toggle);
    if stale || !status.is_empty() {
        let status = if stale {
            format!("Last good preview (stale) · {status}")
        } else {
            status.to_owned()
        };
        bar = bar.child(
            row()
                .min_w(0.0)
                .shrink()
                .px(7.0)
                .h(24.0)
                .items_center()
                .radius(5.0)
                .fill(kit.c.layer_01)
                .child(
                    text(status)
                        .min_w(0.0)
                        .truncate_fade()
                        .font(type_::BODY)
                        .color(theme.text_secondary),
                ),
        );
    }
    let left = if tab.document.is_model() && !state.items_closed {
        modeling::items_width(viewport_width) + 14.0
    } else {
        8.0
    };
    let mut dock = col()
        .key("render-log-overlay")
        .pin(Some(left), None, Some(8.0), Some(8.0))
        .gap(5.0);
    if open {
        let panel = col()
            .key("render-log-content")
            .w_full()
            .max_w(420.0)
            .h(110.0)
            .padding(8.0)
            .fill(kit.c.layer_01)
            .radius(8.0)
            .border(1.0, theme.card_border)
            .hit()
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            })
            .child(
                text(
                    tab.preview
                        .sketch_error
                        .as_ref()
                        .unwrap_or(&tab.preview.message)
                        .clone(),
                )
                .font(type_::BODY)
                .color(theme.text),
            );
        dock = dock.child(kit.elevate(panel, &kit.elevation.floating));
    }
    dock.child(bar)
}

fn preview_pane(state: &State, tab: &tabs::Tab, kit: &Kit, cx: &mut Cx<State>) -> El {
    let id = tab.id;
    let size = cx.layout_size("preview-surface").unwrap_or([500.0, 1.0]);
    col().grow(1.0).min_h(0.0).gap(8.0).child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(
                el().key("preview-surface")
                    .label("Model viewport")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .fill(rune::Color::srgb(0x1a1a1a))
                    .effect(preview::SLOT)
                    .hit()
                    .focusable(true)
                    .cursor(modeling::workspace::cursor(tab))
                    .pointer_buttons([rune::PointerButton::Secondary])
                    .on_pointer_move_local(move |state: &mut State, p, tx| {
                        if let Some(tab) = state.tabs.get_mut(id) {
                            if modeling::workspace::active(tab) {
                                modeling::workspace::hover(tab, [p.x, p.y], [p.w, p.h], tx);
                            } else if modeling::sketch_faces::is_picking(tab) {
                                modeling::sketch_faces::hover(tab, [p.x, p.y], [p.w, p.h]);
                            } else if modeling::placement::active(tab) {
                                modeling::placement::hover(tab, [p.x, p.y], [p.w, p.h]);
                            } else {
                                modeling::solid_selection::hover(tab, [p.x, p.y], [p.w, p.h]);
                            }
                        }
                    })
                    .on_hover_change(move |state: &mut State, hover, _| {
                        if !hover && let Some(tab) = state.tabs.get_mut(id) {
                            modeling::sketch_faces::clear_hover(tab);
                            modeling::placement::clear_hover(tab);
                            modeling::workspace::clear_hover(tab);
                            modeling::solid_selection::clear_hover(tab);
                        }
                    })
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if tx.button() == rune::PointerButton::Secondary {
                            return;
                        }
                        if let Some(tab) = state.tabs.get_mut(id)
                            && !std::mem::take(&mut tab.model_ui.viewport_moved)
                            && let Some(p) = tx.press_point()
                        {
                            if modeling::workspace::active(tab) {
                                tx.focus("preview-surface", false);
                                if modeling::workspace::click(tab, [p.x, p.y], [p.w, p.h]) {
                                    files::sync_title(state, tx);
                                }
                            } else if modeling::boolean_tool::active(tab) {
                                tx.focus("preview-surface", false);
                                modeling::boolean_tool::click(tab, [p.x, p.y], [p.w, p.h]);
                            } else if modeling::sketch_faces::is_picking(tab) {
                                modeling::sketch_faces::click(tab, [p.x, p.y], size);
                            } else if modeling::placement::active(tab) {
                                if modeling::placement::click(tab, [p.x, p.y], size) {
                                    files::sync_title(state, tx);
                                }
                            } else {
                                modeling::solid_selection::click(
                                    tab,
                                    [p.x, p.y],
                                    [p.w, p.h],
                                    tx.mods().shift,
                                    tx.press_clicks(),
                                );
                            }
                        }
                    })
                    .on_drag(move |state: &mut State, drag, tx| {
                        let Some(tab) = state.tabs.get_mut(id) else {
                            return;
                        };
                        if tx.button() == rune::PointerButton::Secondary {
                            modeling::solid_selection::orbit(tab);
                            modeling::sketch_faces::clear_hover(tab);
                            modeling::placement::clear_hover(tab);
                            preview::pan(tab, drag);
                            modeling::workspace::camera_moved(
                                tab,
                                Some(([drag.x, drag.y], [drag.w, drag.h])),
                            );
                            return;
                        }
                        if modeling::workspace::editing(tab) {
                            tab.model_ui.viewport_moved = drag.dx.hypot(drag.dy) > 3.;
                            return;
                        }
                        let camera = &mut tab.camera;
                        if drag.phase == rune::Phase::Down {
                            tab.model_ui.viewport_moved = false;
                            drag.data_xy = [camera.yaw, camera.pitch];
                        } else if tab.model_ui.viewport_moved || drag.dx.hypot(drag.dy) > 3. {
                            tab.model_ui.viewport_moved = true;
                            let limit = std::f32::consts::FRAC_PI_2;
                            camera.yaw = drag.data_xy[0] + drag.dx * 0.01;
                            camera.pitch = (drag.data_xy[1] + drag.dy * 0.01).clamp(-limit, limit);
                            modeling::solid_selection::orbit(tab);
                            if modeling::placement::active(tab) {
                                modeling::placement::hover(tab, [drag.x, drag.y], [drag.w, drag.h]);
                            } else if modeling::sketch_faces::is_picking(tab) {
                                modeling::sketch_faces::hover(
                                    tab,
                                    [drag.x, drag.y],
                                    [drag.w, drag.h],
                                );
                            }
                        }
                    })
                    .on_wheel(move |state: &mut State, event, _| {
                        let Some(tab) = state.tabs.get_mut(id) else {
                            return false;
                        };
                        let camera = &mut tab.camera;
                        // Keep a finite scale for projection math without a practical zoom-out stop.
                        camera.zoom = (camera.zoom * (event.dy * 0.005).exp()).clamp(1e-6, 8.0);
                        modeling::workspace::camera_moved(tab, None);
                        modeling::solid_selection::orbit(tab);
                        true
                    }),
            )
            .children(
                tab.document
                    .is_model()
                    .then(|| modeling::outlines(tab, size)),
            )
            .children(
                tab.document
                    .is_model()
                    .then(|| modeling::left_overlay(state, tab, kit, size[0], 8.0)),
            )
            .children(modeling::extrude::overlay(tab, kit, size))
            .children(modeling::edge_treatment::overlay(tab, kit, size))
            .children(modeling::boolean_tool::overlay(tab, kit, size))
            .children(modeling::snapping::overlay(tab, kit, size))
            .children(modeling::workspace::plane_picker(tab, size))
            .children(modeling::workspace::hint(tab, kit))
            .children(modeling::workspace::constraint_markers(tab, kit, size))
            .children(modeling::workspace::dimensions(tab, kit, size))
            .children(movie_presentation::label(tab, kit))
            .children(modeling::selection_badge(tab, kit))
            .child(preview_log_overlay(state, tab, kit, size[0]))
            .child(customize::overlay(
                tab,
                kit,
                view_cube::widget(&tab.camera, state.cube_hover),
            )),
    )
}

fn tool_key(state: &mut State, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
    #[cfg(feature = "solidcraft")]
    if state.studio.is_some() {
        return event.edit_command() == Some('z') && studio::undo(state, event.mods.shift, tx);
    }
    let Some(tab) = state.tabs.active_mut() else {
        return false;
    };
    if event.key == rune::Key::Escape {
        if modeling::extrude::current(tab).is_some() || modeling::edge_treatment::active(tab) {
            return modeling::cancel_tools(tab);
        }
        return std::mem::take(&mut tab.camera.appearance_open)
            || modeling::parameters::discard(tab)
            || modeling::workspace::escape(tab, tx)
            || modeling::cancel_tools(tab)
            || modeling::solid_selection::clear(tab);
    }
    if tab.document.is_model() && !tab.show_model_code && event.edit_command() == Some('z') {
        if event.mods.shift {
            tab.document.edit.redo();
        } else {
            tab.document.edit.undo();
        }
        modeling::parameters::discard(tab);
        modeling::workspace::discard_draft(tab);
        files::sync_title(state, tx);
        return true;
    }
    if event.key == rune::Key::Enter
        && tx.focused() == Some("preview-surface")
        && !tx.key_repeat()
        && modeling::boolean_tool::active(tab)
    {
        return modeling::boolean_tool::apply(state, tx);
    }
    if modeling::workspace::key(tab, event, tx) {
        files::sync_title(state, tx);
        return true;
    }
    let confirm = matches!(event.key, rune::Key::Enter | rune::Key::Tab)
        && !event.mods.shift
        && !event.mods.cmd
        && !event.mods.ctrl
        && !event.mods.alt
        && !tx.key_repeat();
    if confirm {
        let local = |scope| {
            tx.focused_path()
                .is_some_and(|path| path.split('/').any(|key| key == scope))
        };
        let viewport = tx.focused().is_none_or(|key| key == "preview-surface");
        if modeling::extrude::current(tab).is_some() && (viewport || local("model-extrude-overlay"))
        {
            if event.key == rune::Key::Tab
                && !local("model-extrude-results")
                && modeling::extrude::focus_result(tab, tx)
            {
                return true;
            }
            if modeling::extrude::commit(tab) {
                files::sync_title(state, tx);
            }
            return true;
        }
        if modeling::edge_treatment::active(tab)
            && (viewport
                || local("model-edge-treatment-controls")
                || local("model-edge-treatment-handle"))
        {
            return modeling::edge_treatment::apply(state, tx);
        }
        let pattern = (event.key == rune::Key::Enter
            && (viewport || local("model-linear-pattern-controls")))
            || (event.key == rune::Key::Tab && local("model-pattern-spacing-2"));
        if event.key == rune::Key::Enter && modeling::workspace::enter_dimension(tab, tx) {
            files::sync_title(state, tx);
            return true;
        }
        if pattern {
            return modeling::confirm_linear_pattern(state, tx);
        }
    }
    false
}

fn build_app() -> rune::App<State> {
    let mut spec = AppSpec::new("Scadence", (1280.0, 800.0), State::default, view);
    spec.poll = Some(poll_render);
    spec.on_key = Some(tool_key);
    #[cfg(feature = "solidcraft")]
    {
        spec.setup = Some(|state, wake| state.studio_waker = Some(wake));
    }
    rune::App::new(spec)
        .on_modifiers(|s: &mut State, mods, _| {
            if let Some(tab) = s.tabs.active_mut() {
                modeling::workspace::modifiers(tab, mods.shift);
            }
        })
        .titlebar(rune::Titlebar::new(TITLEBAR_HEIGHT))
        .compositor(preview::Preview::default())
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let command = match first.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("export") => Some(export::run_cli(&mut args)),
        Some("animate") => Some(movie::run_cli(&mut args)),
        Some("--movie-worker") => Some(movie::run_worker(&mut args)),
        _ => None,
    };
    if let Some(result) = command {
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return;
    }
    if let Err(error) = rune::set_app_icon(include_bytes!("../assets/scadence.png").to_vec()) {
        eprintln!("Could not load the Scadence app icon: {error}");
    }
    let app = build_app();
    let mut state = State::default();
    state.file_menu.install(app.handle());
    let app = match first {
        Some(arg)
            if !arg.as_encoded_bytes().starts_with(b"-")
                && std::path::Path::new(&arg).extension() == Some("scadence".as_ref()) =>
        {
            state.startup_file = Some(arg.into());
            app.with_state(state)
                .args(args.map(|arg| arg.to_string_lossy().into_owned()))
        }
        _ => app.with_state(state),
    };
    application_menu(files::MenuAvailability::default())
        .into_iter()
        .fold(app, rune::App::menu_item)
        .run();
}

fn application_menu(available: files::MenuAvailability) -> Vec<rune::MenuItem<State>> {
    let mut menu = files::menu(available);
    menu.extend([
        rune::MenuItem::new("Fit Model", |state: &mut State, _| {
            if let Some(tab) = state.tabs.active_mut() {
                preview::fit(tab);
            }
        })
        .id("view-fit")
        .menu("View")
        .key_equivalent("mod+0".parse().expect("valid Fit Model shortcut")),
        rune::MenuItem::new("Orthographic", |state: &mut State, _| {
            if let Some(tab) = state.tabs.active_mut() {
                tab.camera.field_of_view = 0.;
            }
        })
        .id("view-orthographic")
        .menu("View"),
    ]);
    menu
}
