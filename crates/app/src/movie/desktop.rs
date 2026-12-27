use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use rune::{El, FileDialogOptions, Tx, row, text};
use rune_kit_core::{Button, Kit};

use crate::State;

#[derive(Default)]
pub(crate) struct Desktop {
    waiting: Option<Export>,
    job: Option<Receiver<Result<PathBuf, String>>>,
    message: Option<String>,
}

struct Export {
    source: String,
    path: Option<PathBuf>,
    output: PathBuf,
}

pub(crate) fn poll_desktop(state: &mut State, tx: &mut Tx) -> bool {
    let desktop = &mut state.movie_desktop;
    let Some(job) = &desktop.job else {
        return false;
    };
    let result = match job.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(50));
            return false;
        }
        Err(TryRecvError::Disconnected) => Err("The recorder stopped unexpectedly".into()),
    };
    desktop.job = None;
    desktop.message = Some(match result {
        Ok(path) => format!("Build movie saved to {}", path.display()),
        Err(error) => format!("Build movie export failed: {error}"),
    });
    true
}

pub(crate) fn choose_output(state: &mut State, tx: &mut Tx) {
    if !state.file_menu.available.movie
        || state.movie_desktop.job.is_some()
        || state.movie_desktop.waiting.is_some()
    {
        return;
    }
    let Some(tab) = state.tabs.active() else {
        return;
    };
    let source = tab.document.edit.text.clone();
    let path = tab.document.path().map(Path::to_owned);
    let name = Path::new(&tab.document.name()).with_extension("mp4");
    let options = FileDialogOptions {
        title: "Export Build Movie".into(),
        file_name: name.to_str().map(str::to_owned),
        directory: path.as_deref().and_then(Path::parent).map(Path::to_owned),
        ..Default::default()
    };
    tx.save_file(options, move |state: &mut State, result, tx| match result {
        Ok(Some(mut output)) => {
            if output.extension().is_none() {
                output.set_extension("mp4");
            }
            let request = Export {
                source,
                path,
                output,
            };
            if request.output.symlink_metadata().is_ok() {
                state.movie_desktop.waiting = Some(request);
            } else {
                start(state, tx, request, false);
            }
        }
        Ok(None) => {}
        Err(error) => state.movie_desktop.message = Some(format!("Export dialog failed: {error}")),
    });
}

fn start(state: &mut State, tx: &mut Tx, request: Export, replace: bool) {
    let (sender, receiver) = mpsc::channel();
    match std::thread::Builder::new()
        .name("scadence-movie".into())
        .spawn(move || {
            let _ = sender.send(record(request, replace));
        }) {
        Ok(_) => {
            state.movie_desktop.job = Some(receiver);
            state.movie_desktop.message = Some("Recording build movie…".into());
            tx.wake_after(Duration::ZERO);
        }
        Err(error) => {
            state.movie_desktop.message = Some(format!("Could not start the recorder: {error}"))
        }
    }
}

fn record(request: Export, replace: bool) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut child = Command::new(exe)
        .arg("--movie-worker")
        .arg(request.path.unwrap_or_default())
        .arg(&request.output)
        .arg(if replace { "replace" } else { "new" })
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let write = child
        .stdin
        .take()
        .unwrap()
        .write_all(request.source.as_bytes());
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let diagnostics = String::from_utf8_lossy(&output.stderr);
        return Err(diagnostics
            .lines()
            .last()
            .unwrap_or("The recorder failed")
            .to_owned());
    }
    write.map_err(|error| error.to_string())?;
    Ok(request.output)
}

pub(crate) fn run_worker(args: impl IntoIterator<Item = OsString>) -> Result<(), String> {
    let args: Vec<_> = args.into_iter().collect();
    let [path, destination, policy] = args.as_slice() else {
        return Err("Invalid movie worker request".into());
    };
    if policy != "replace" && policy != "new" {
        return Err("Invalid movie destination policy".into());
    }
    let mut source = String::new();
    std::io::stdin()
        .read_to_string(&mut source)
        .map_err(|error| error.to_string())?;
    let path = (!path.is_empty()).then(|| PathBuf::from(path));
    super::export(source, path, Path::new(destination), policy == "replace")
}

pub(crate) fn status(state: &State, kit: &Kit) -> Option<El> {
    let desktop = &state.movie_desktop;
    let row = || {
        row()
            .key("movie-status")
            .items_center()
            .gap(8.)
            .padding(8.)
            .fill(kit.c.layer_01)
    };
    if let Some(request) = &desktop.waiting {
        return Some(
            row()
                .child(
                    text(format!("Replace {}?", request.output.display()))
                        .color(kit.c.text_base)
                        .truncate_fade()
                        .shrink(),
                )
                .child(
                    Button::new("Replace")
                        .on_press(|state: &mut State, tx: &mut Tx| {
                            if let Some(request) = state.movie_desktop.waiting.take() {
                                start(state, tx, request, true);
                            }
                        })
                        .build(kit)
                        .key("movie-replace"),
                )
                .child(
                    Button::new("Cancel")
                        .on_press(|state: &mut State| {
                            state.movie_desktop.waiting = None;
                        })
                        .build(kit)
                        .key("movie-cancel"),
                ),
        );
    }
    let message = desktop.message.as_ref()?;
    let mut result = row().child(
        text(message.clone())
            .color(kit.c.text_base)
            .truncate_fade()
            .shrink(),
    );
    if desktop.job.is_none() {
        result = result.child(
            Button::new("Dismiss")
                .on_press(|state: &mut State| {
                    state.movie_desktop.message = None;
                })
                .build(kit)
                .key("movie-dismiss"),
        );
    }
    Some(result)
}
