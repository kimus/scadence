use rune::{Color, El, Shape, canvas};

pub(crate) const FRAMES: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Sketch,
    Line,
    Rectangle,
    Slot,
    Circle,
    Arc,
    Solids,
    Box,
    Extrude,
    Pattern,
    Split,
    MoveFace,
    Subtract,
    Intersect,
    Cutter,
    Chamfer,
    Fillet,
}

impl Tool {
    pub(crate) fn sketch_key(self) -> Option<&'static str> {
        match self {
            Self::Line => Some("model-sketch-line"),
            Self::Rectangle => Some("model-rectangle"),
            Self::Slot => Some("model-slot"),
            Self::Circle => Some("model-circle"),
            Self::Arc => Some("model-arc"),
            _ => None,
        }
    }
}

pub(crate) struct Click {
    pub(crate) tool: Tool,
    pub(crate) label: Option<String>,
    progress: f32,
}

impl Click {
    pub(super) fn new(tool: Tool, frame: usize) -> Self {
        Self {
            tool,
            label: None,
            progress: frame as f32 / (FRAMES - 1) as f32,
        }
    }

    pub(crate) fn down(&self) -> bool {
        (0.50..0.72).contains(&self.progress)
    }

    pub(crate) fn marker(&self) -> El {
        let approach = (self.progress / 0.5).clamp(0., 1.);
        let [x, y] = [23. + 24. * (1. - approach), 23. + 14. * (1. - approach)];
        let mut shape = Shape::new();
        if self.progress >= 0.5 {
            let phase = (self.progress - 0.5) * 2.;
            let ring: Vec<_> = (0..=24)
                .map(|i| {
                    let a = std::f32::consts::TAU * i as f32 / 24.;
                    let r = 5. + 15. * phase;
                    [23. + r * a.cos(), 23. + r * a.sin()]
                })
                .collect();
            shape = shape.stroke(
                ring,
                2.4,
                Color {
                    r: 0.35,
                    g: 0.85,
                    b: 1.,
                    a: 1. - phase * 0.8,
                },
            );
        }
        let cursor = [
            [x, y],
            [x, y + 16.],
            [x + 4.5, y + 12.],
            [x + 8.5, y + 17.],
            [x + 11., y + 15.],
            [x + 7., y + 10.],
            [x + 13.5, y + 10.],
        ];
        shape = shape
            .stroke(
                cursor.into_iter().chain([cursor[0]]).collect::<Vec<_>>(),
                2.6,
                Color::srgb(0x10212c),
            )
            .fill(cursor.to_vec(), Color::srgb(0xf6faff));
        canvas(shape)
            .pin(Some(-8.), Some(-10.), None, None)
            .size(70., 60.)
            .key("movie-tool-click")
            .inert()
    }
}

pub(super) fn before(operation: &str) -> &'static [Tool] {
    match operation {
        "Box" => &[Tool::Solids, Tool::Box],
        "Extrude" => &[Tool::Extrude],
        "Linear Pattern" => &[Tool::Pattern],
        "Move Face" => &[Tool::MoveFace],
        "Split" => &[Tool::Split],
        "Subtract" => &[Tool::Subtract, Tool::Cutter],
        "Intersect" => &[Tool::Intersect, Tool::Cutter],
        _ => &[],
    }
}

pub(super) fn after(operation: &str) -> Option<Tool> {
    match operation {
        "Chamfer" => Some(Tool::Chamfer),
        "Fillet" => Some(Tool::Fillet),
        _ => None,
    }
}
