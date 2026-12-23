use rune::tok::{self, type_};
use rune::{Color, El, Shape, canvas, col, row, text};
use rune_kit_core::{Button, Kit};

use crate::{State, files};

pub fn view(state: &State, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let mut welcome = col()
        .key("welcome")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .center()
        .gap(16.0)
        .child(illustration())
        .child(
            text("Welcome to Scadence")
                .font(type_::TITLE)
                .color(theme.text),
        )
        .child(
            text("Open a project folder or a file to get started.")
                .font(type_::BODY)
                .color(theme.text_secondary),
        )
        .child(
            row()
                .gap(8.0)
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

fn illustration() -> El {
    let ink = |r, g, b, a| Color { r, g, b, a };
    let grid = ink(0.23, 0.39, 0.55, 0.4);
    let edge = ink(0.42, 0.68, 0.96, 1.0);
    let mut shape = Shape::new();
    for i in 0..=6 {
        let t = i as f32 * 15.0;
        shape = shape
            .stroke(
                vec![[6.0 + t, 106.0 - t * 0.5], [96.0 + t, 151.0 - t * 0.5]],
                1.0,
                grid,
            )
            .stroke(
                vec![[6.0 + t, 106.0 + t * 0.5], [96.0 + t, 61.0 + t * 0.5]],
                1.0,
                grid,
            );
    }
    let top = [96.0, 10.0];
    let left = [51.0, 33.0];
    let middle = [96.0, 56.0];
    let right = [141.0, 33.0];
    let bottom = [96.0, 111.0];
    let faces = [
        ([top, left, middle, right], ink(0.23, 0.44, 0.70, 1.0)),
        (
            [left, middle, bottom, [51.0, 88.0]],
            ink(0.12, 0.24, 0.43, 1.0),
        ),
        (
            [middle, right, [141.0, 88.0], bottom],
            ink(0.16, 0.32, 0.56, 1.0),
        ),
    ];
    for (corners, fill) in faces {
        shape = shape.fill(corners.to_vec(), fill).stroke(
            corners.into_iter().chain([corners[0]]).collect::<Vec<_>>(),
            1.5,
            edge,
        );
    }
    canvas(shape).size(192.0, 154.0).inert()
}
