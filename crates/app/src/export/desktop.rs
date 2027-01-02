use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use rune::{El, FileDialogOptions, Tx, row, text};
use rune_kit_core::{Button, Kit};

use super::{Format, Request, Source};
use crate::State;

#[derive(Default)]
pub(crate) struct Desktop {
    waiting: Option<Request>,
    job: Option<Receiver<Result<String, String>>>,
    message: Option<String>,
}

pub(crate) fn choose_output(state: &mut State, tx: &mut Tx) {
    if !state.file_menu.available.export
        || state.export_desktop.job.is_some()
        || state.export_desktop.waiting.is_some()
    {
        return;
    }
    let Some(tab) = state.tabs.active() else {
        return;
    };
    let format = if tab.document.is_model() {
        Format::Scadence
    } else if tab.document.is_scad() {
        Format::OpenScad
    } else {
        return;
    };
    let source = Source {
        format,
        text: tab.document.edit.text.clone(),
        path: tab.document.path().map(Path::to_owned),
        overrides: if format == Format::OpenScad {
            tab.customize.overrides()
        } else {
            Vec::new()
        },
    };
    let formats = format.destinations();
    let options = FileDialogOptions {
        title: "Export Geometry".into(),
        confirm_label: Some("Export".into()),
        directory: source
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned),
        file_name: Path::new(&tab.document.name())
            .with_extension(formats[0].extension())
            .to_str()
            .map(str::to_owned),
        filters: formats
            .iter()
            .map(|format| (format_name(*format).into(), vec![format.extension().into()]))
            .collect(),
        ..Default::default()
    };
    tx.save_file_with_filter(options, move |state: &mut State, answer, tx| {
        let choice = match answer {
            Ok(Some(choice)) => choice,
            Ok(None) => return,
            Err(error) => {
                state.export_desktop.message = Some(format!("Export dialog failed: {error}"));
                return;
            }
        };
        let mut path = choice.path;
        if let Some(format) = choice.filter_index.and_then(|index| formats.get(index)) {
            path.set_extension(format.extension());
        } else if path.extension().is_none() {
            path.set_extension(formats[0].extension());
        }
        match Request::new(source, path) {
            Ok(request) if request.output.symlink_metadata().is_ok() => {
                state.export_desktop.waiting = Some(request);
            }
            Ok(request) => start(state, tx, request, false),
            Err(error) => state.export_desktop.message = Some(error),
        }
    });
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Scadence => "Scadence Imported Geometry",
        Format::OpenScad => "OpenSCAD",
        Format::Stl => "STL",
        Format::ThreeMf => "3MF",
        Format::SolidCraft => "SolidCraft Design",
    }
}

fn start(state: &mut State, tx: &mut Tx, request: Request, replace: bool) {
    let (sender, receiver) = mpsc::channel();
    match std::thread::Builder::new()
        .name("scadence-export".into())
        .spawn(move || {
            let result = request.convert(replace).map(|()| request.completion());
            let _ = sender.send(result);
        }) {
        Ok(_) => {
            state.export_desktop.job = Some(receiver);
            state.export_desktop.message = Some("Exporting geometry…".into());
            tx.wake_after(Duration::ZERO);
        }
        Err(error) => {
            state.export_desktop.message = Some(format!("Could not start the export: {error}"))
        }
    }
}

pub(crate) fn poll_desktop(state: &mut State, tx: &mut Tx) -> bool {
    let desktop = &mut state.export_desktop;
    let Some(job) = &desktop.job else {
        return false;
    };
    let result = match job.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(50));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err("The export worker stopped unexpectedly".into()),
    };
    desktop.job = None;
    desktop.message = Some(result.unwrap_or_else(|error| format!("Export failed: {error}")));
    true
}

pub(crate) fn status(state: &State, kit: &Kit) -> Option<El> {
    let desktop = &state.export_desktop;
    let banner = || {
        row()
            .key("export-status")
            .items_center()
            .gap(8.)
            .padding(8.)
            .fill(kit.c.layer_01)
    };
    if let Some(request) = &desktop.waiting {
        return Some(
            banner()
                .child(
                    text(format!("Replace {}?", request.output.display()))
                        .color(kit.c.text_base)
                        .truncate_fade()
                        .shrink(),
                )
                .child(
                    Button::new("Replace")
                        .on_press(|state: &mut State, tx: &mut Tx| {
                            if let Some(request) = state.export_desktop.waiting.take() {
                                start(state, tx, request, true);
                            }
                        })
                        .build(kit)
                        .key("export-replace"),
                )
                .child(
                    Button::new("Cancel")
                        .on_press(|state: &mut State| {
                            state.export_desktop.waiting = None;
                        })
                        .build(kit)
                        .key("export-cancel"),
                ),
        );
    }
    let message = desktop.message.as_ref()?;
    let mut banner = banner().child(
        text(message.clone())
            .color(kit.c.text_base)
            .truncate_fade()
            .shrink(),
    );
    if desktop.job.is_none() {
        banner = banner.child(
            Button::new("Dismiss")
                .on_press(|state: &mut State| {
                    state.export_desktop.message = None;
                })
                .build(kit)
                .key("export-dismiss"),
        );
    }
    Some(banner)
}
