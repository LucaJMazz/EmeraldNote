//! The paper: background colour plus lines, squares or dots.
//!
//! The paper is drawn in page coordinates, so it pans and zooms with the
//! content. We only draw the lines that are actually visible.

use eframe::egui::{Color32, Painter, Rect, Stroke, pos2};

use crate::canvas::Camera;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum PaperKind {
    Blank,
    Lined,
    Graph,
    Dots,
}

impl PaperKind {
    /// All kinds, in the order they appear in the menu.
    pub const ALL: [Self; 4] = [Self::Blank, Self::Lined, Self::Graph, Self::Dots];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blank => "Blank",
            Self::Lined => "Lined",
            Self::Graph => "Graph",
            Self::Dots => "Dots",
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Paper {
    pub kind: PaperKind,
    /// Distance between lines, in page units.
    pub spacing: f32,
    /// Line thickness in page units (1 page unit = 1 screen point at 100% zoom).
    /// Default 1.0 matches the original hardcoded stroke width.
    #[serde(default = "default_line_thickness")]
    pub line_thickness: f32,
    #[serde(
        serialize_with = "crate::serde_helpers::serialize_color32",
        deserialize_with = "crate::serde_helpers::deserialize_color32"
    )]
    pub line_color: Color32,
    #[serde(
        serialize_with = "crate::serde_helpers::serialize_color32",
        deserialize_with = "crate::serde_helpers::deserialize_color32"
    )]
    pub background: Color32,
}

fn default_line_thickness() -> f32 {
    1.0
}

impl Default for Paper {
    fn default() -> Self {
        // The requested default look: dark mode, lined paper.
        Self {
            kind: PaperKind::Lined,
            spacing: 32.0,
            line_thickness: default_line_thickness(),
            line_color: Color32::from_rgb(52, 56, 63),
            background: Color32::from_rgb(24, 26, 29),
        }
    }
}

pub fn paint(painter: &Painter, viewport: Rect, camera: &Camera, paper: &Paper) {
    painter.rect_filled(viewport, 0.0, paper.background);

    if paper.kind == PaperKind::Blank {
        return;
    }

    // When you zoom out, the lines would become a solid grey mush. So we
    // double the spacing until there is room to breathe on screen.
    let min_screen_spacing = if paper.kind == PaperKind::Dots {
        14.0
    } else {
        8.0
    };
    let mut spacing = paper.spacing;
    while spacing * camera.zoom < min_screen_spacing {
        spacing *= 2.0;
    }

    let world = camera.visible_world(viewport);
    let stroke = Stroke::new(paper.line_thickness, paper.line_color);
    // Dot radius scales with line thickness; 1.3 was the old radius at thickness 1.0.
    let dot_radius = 1.3 * paper.line_thickness;

    // Horizontal lines: needed by lined and graph paper.
    if matches!(paper.kind, PaperKind::Lined | PaperKind::Graph) {
        let first = (world.min.y / spacing).floor() as i64;
        let last = (world.max.y / spacing).ceil() as i64;
        for i in first..=last {
            let y = camera
                .world_to_screen(pos2(0.0, i as f32 * spacing), viewport)
                .y;
            painter.hline(viewport.x_range(), y, stroke);
        }
    }

    // Vertical lines: graph paper only.
    if paper.kind == PaperKind::Graph {
        let first = (world.min.x / spacing).floor() as i64;
        let last = (world.max.x / spacing).ceil() as i64;
        for i in first..=last {
            let x = camera
                .world_to_screen(pos2(i as f32 * spacing, 0.0), viewport)
                .x;
            painter.vline(x, viewport.y_range(), stroke);
        }
    }

    // Dots: one at every intersection.
    if paper.kind == PaperKind::Dots {
        let first_x = (world.min.x / spacing).floor() as i64;
        let last_x = (world.max.x / spacing).ceil() as i64;
        let first_y = (world.min.y / spacing).floor() as i64;
        let last_y = (world.max.y / spacing).ceil() as i64;

        for ix in first_x..=last_x {
            for iy in first_y..=last_y {
                let p = camera
                    .world_to_screen(pos2(ix as f32 * spacing, iy as f32 * spacing), viewport);
                painter.circle_filled(p, dot_radius, paper.line_color);
            }
        }
    }
}
