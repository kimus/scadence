use std::sync::LazyLock;

use rune::tok::{self, type_};
use rune::{El, Pixels, SvgRasterOptions, col, el, row, svg_rgba_with_options, text};
use rune_kit_core::{Button, Kit};

use crate::{State, files};

static LOGO: LazyLock<Option<Pixels>> = LazyLock::new(|| {
    let svg = include_bytes!("../../../assets/scadence-logo.svg");
    let (width, height, rgba) = svg_rgba_with_options(svg, &SvgRasterOptions::new(320)).ok()?;
    Some(Pixels::from_rgba(width, height, rgba))
});

pub fn view(state: &State, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let mut welcome = col()
        .key("welcome")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .center()
        .gap(16.0);
    if let Some(logo) = LOGO.as_ref() {
        welcome = welcome.child(
            el().key("welcome-logo")
                .size(160.0, 160.0)
                .pixels(logo)
                .inert(),
        );
    }
    welcome = welcome
        .child(
            text("Welcome to Scadence")
                .font(type_::TITLE)
                .color(theme.text),
        )
        .child(
            text("Create a file, or open a project or file to get started.")
                .font(type_::BODY)
                .color(theme.text_secondary),
        )
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("New File…")
                        .on_press(files::new_file)
                        .build(kit)
                        .key("welcome-new-file"),
                )
                .child(
                    Button::new("Open Project…")
                        .on_press(files::choose_folder)
                        .build(kit)
                        .key("welcome-open-project"),
                )
                .child(
                    Button::new("Open File…")
                        .on_press(files::choose_file)
                        .build(kit)
                        .key("welcome-open-file"),
                ),
        );
    if let Some(error) = &state.file_error {
        welcome = welcome.child(text(error.clone()).font(type_::BODY).color(theme.text));
    }
    welcome
}
