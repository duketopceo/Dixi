//! Projection dock overlay.

use rune::Shape;

use crate::views::{BG, BORDER, CYAN, MUTED};

/// Draws the bottom dock pill, hidden during calibration.
pub fn draw_dock(mut shape: Shape, width: f32, height: f32) -> Shape {
    let dock_w = width * 0.30;
    let dock_h = height * 0.07;
    let x = (width - dock_w) / 2.0;
    let y = height - dock_h - height * 0.02;
    shape = shape.rect([x, y, dock_w, dock_h], BG.alpha(0.85));
    shape = shape.stroke(
        vec![
            [x, y],
            [x + dock_w, y],
            [x + dock_w, y + dock_h],
            [x, y + dock_h],
            [x, y],
        ],
        1.5,
        BORDER,
    );
    let slot = dock_w / 4.0;
    for index in 0..3 {
        let cx = x + slot * (index as f32 + 0.5);
        let cy = y + dock_h / 2.0;
        let radius = dock_h * 0.22;
        shape = shape.fill(
            vec![
                [cx - radius, cy - radius],
                [cx + radius, cy - radius],
                [cx + radius, cy + radius],
                [cx - radius, cy + radius],
            ],
            if index == 1 { CYAN } else { MUTED },
        );
    }
    shape
}
