//! Fullscreen projection overlay view.

use rune::{Cx, El, LineCap, Shape, canvas_with, col, text};

use crate::state::SceneId;
use crate::views::{
    AMBER, BG, CYAN, GREEN, MUTED, PINK, ProjectionSnapshot, TEXT, body, mono, point_on_canvas,
    snapshot,
};
use crate::windows::WindowState;

/// Renders the projection canvas with all overlays.
pub fn view(state: &WindowState, _cx: &mut Cx<WindowState>) -> El {
    let Some(engine) = state.lock_engine() else {
        return col()
            .fill(BG)
            .w_full()
            .h_full()
            .child(text("Dixi projection"));
    };
    let snap = snapshot(&engine);
    drop(engine);
    let scene = build_scene(&snap);
    let mut root = col().w_full().h_full().fill(BG).child(scene);
    if snap.launcher_open {
        root = root.child(super::launcher::projection_overlay(
            snap.status.is_running(),
            snap.scene,
        ));
    }
    if snap.hud_visible {
        root = root.child(hud(&snap));
    }
    if snap.debug_console {
        root = root.child(debug_panel(&snap));
    }
    if let Some(error) = &snap.error {
        root = root.child(
            text(error.clone())
                .font(body())
                .color(PINK)
                .fill(BG.alpha(0.9))
                .px(14.0)
                .py(10.0)
                .absolute(18.0, 54.0),
        );
    }
    root
}

fn build_scene(snap: &ProjectionSnapshot) -> El {
    let owned = snap.clone();
    canvas_with(move |[w, h], _scale| build_shape(&owned, w, h))
        .w_full()
        .h_full()
        .fill(BG)
}

fn build_shape(snap: &ProjectionSnapshot, w: f32, h: f32) -> Shape {
    let mut shape = Shape::new();
    for x in 0..4 {
        let fraction = x as f32 / 4.0;
        shape = shape.line(
            [fraction * w, 0.0],
            [fraction * w, h],
            1.0 / 2.0,
            LineCap::Butt,
            CYAN.alpha(0.08),
        );
    }
    for y in 0..4 {
        let fraction = y as f32 / 4.0;
        shape = shape.line(
            [0.0, fraction * h],
            [w, fraction * h],
            1.0 / 2.0,
            LineCap::Butt,
            CYAN.alpha(0.08),
        );
    }
    if snap.status.is_running() && !snap.launcher_open && !snap.calibrating {
        match snap.scene {
            SceneId::Draw => shape = draw_strokes(shape, snap, w, h),
            SceneId::Shapes => shape = draw_shapes(shape, snap, w, h),
        }
    }
    if snap.overlays.landmarks || snap.overlays.connections {
        shape = draw_hands(shape, snap, w, h);
    }
    if snap.overlays.face_box || snap.overlays.face_keypoints || snap.overlays.face_mesh {
        shape = draw_face(shape, snap, w, h);
    }
    if snap.overlays.homography_grid {
        shape = draw_grid(shape, w, h);
    }
    if snap.calibrating || snap.calibration_flash > 0.0 {
        shape = draw_calibration(shape, snap, w, h);
    }
    if snap.dock_visible && snap.status.is_running() {
        shape = super::dock::draw_dock(shape, w, h);
    }
    for cursor in &snap.cursors {
        let center = point_on_canvas(cursor.position, w, h);
        let radius = if cursor.pinching { 18.0 } else { 12.0 };
        let color = match cursor.hand {
            dixi_core::scene::Hand::Left => PINK,
            dixi_core::scene::Hand::Right => CYAN,
        };
        shape = circle(shape, center, radius, color);
        if cursor.pinching {
            shape = circle(shape, center, radius + 6.0, color.alpha(0.35));
        }
    }
    shape
}

fn draw_strokes(mut shape: Shape, snap: &ProjectionSnapshot, w: f32, h: f32) -> Shape {
    for stroke in &snap.draw_model.strokes {
        let color = super::rgb(stroke.color);
        let points: Vec<[f32; 2]> = stroke
            .points
            .iter()
            .map(|point| [point.x as f32 * w, point.y as f32 * h])
            .collect();
        if points.len() == 1 {
            shape = circle(shape, points[0], stroke.width as f32, color);
        } else if points.len() > 1 {
            shape = shape.stroke(points, stroke.width as f32, color);
        }
    }
    shape
}

fn draw_shapes(mut shape: Shape, snap: &ProjectionSnapshot, w: f32, h: f32) -> Shape {
    let unit = w.min(h);
    for model in &snap.shapes_model.shapes {
        let center = point_on_canvas(model.position, w, h);
        let radius = 0.07 * unit * model.scale as f32;
        let color = super::rgb(model.color);
        let polygon = match model.kind {
            dixi_core::scenes::shapes::ShapeKind::Circle => Some(polygon(center, radius, 28)),
            dixi_core::scenes::shapes::ShapeKind::Square => Some(vec![
                [center[0] - radius, center[1] - radius],
                [center[0] + radius, center[1] - radius],
                [center[0] + radius, center[1] + radius],
                [center[0] - radius, center[1] + radius],
            ]),
            dixi_core::scenes::shapes::ShapeKind::Triangle => Some(vec![
                [center[0], center[1] - radius],
                [center[0] + radius, center[1] + radius],
                [center[0] - radius, center[1] + radius],
            ]),
        };
        if let Some(points) = polygon {
            shape = shape.fill(points.clone(), color.alpha(0.75));
            let grabbed = snap.shapes_model.grabbed.iter().any(|id| id == &model.id);
            if grabbed {
                let mut outline = points;
                outline.push(outline[0]);
                shape = shape.stroke(outline, 3.0, TEXT);
            }
        }
    }
    shape
}

fn draw_hands(mut shape: Shape, snap: &ProjectionSnapshot, w: f32, h: f32) -> Shape {
    for (index, landmarks) in snap.hands.iter().enumerate() {
        let hand = snap
            .hand_ids
            .get(index)
            .copied()
            .unwrap_or(dixi_core::scene::Hand::Left);
        let color = match hand {
            dixi_core::scene::Hand::Left => PINK,
            dixi_core::scene::Hand::Right => CYAN,
        };
        let points: Vec<[f32; 2]> = landmarks
            .iter()
            .map(|point| [point.x as f32 * w, point.y as f32 * h])
            .collect();
        if snap.overlays.landmarks {
            for point in &points {
                shape = circle(shape, *point, 4.0, color);
            }
        }
        if snap.overlays.connections {
            for (a, b) in super::overlays::HAND_CONNECTIONS {
                if let (Some(from), Some(to)) = (points.get(a), points.get(b)) {
                    shape = shape.line(*from, *to, 2.0, LineCap::Round, color.alpha(0.8));
                }
            }
        }
    }
    shape
}

fn draw_face(mut shape: Shape, snap: &ProjectionSnapshot, w: f32, h: f32) -> Shape {
    let Some(face) = &snap.face else {
        return shape;
    };
    let color = AMBER;
    if snap.overlays.face_box {
        let bbox = face.bounding_box;
        let rect = [
            bbox.x_min as f32 * w,
            bbox.y_min as f32 * h,
            bbox.width as f32 * w,
            bbox.height as f32 * h,
        ];
        shape = shape.stroke(
            vec![
                [rect[0], rect[1]],
                [rect[0] + rect[2], rect[1]],
                [rect[0] + rect[2], rect[1] + rect[3]],
                [rect[0], rect[1] + rect[3]],
                [rect[0], rect[1]],
            ],
            2.0,
            color,
        );
    }
    if snap.overlays.face_mesh {
        for point in &face.landmarks {
            shape = circle(
                shape,
                [point.x as f32 * w, point.y as f32 * h],
                1.5,
                color.alpha(0.65),
            );
        }
    }
    if snap.overlays.face_keypoints {
        for point in [
            face.key_points.left_eye,
            face.key_points.right_eye,
            face.key_points.nose_tip,
            face.key_points.mouth_center,
        ] {
            shape = circle(shape, [point[0] as f32 * w, point[1] as f32 * h], 5.0, PINK);
        }
    }
    shape
}

fn draw_grid(mut shape: Shape, w: f32, h: f32) -> Shape {
    for (from, to) in super::overlays::grid_lines(4, w, h) {
        shape = shape.line(from, to, 1.0, LineCap::Butt, GREEN.alpha(0.5));
    }
    shape
}

fn draw_calibration(mut shape: Shape, snap: &ProjectionSnapshot, w: f32, h: f32) -> Shape {
    let corners = [[0.05, 0.05], [0.95, 0.05], [0.95, 0.95], [0.05, 0.95]];
    for (index, corner) in corners.iter().enumerate() {
        let center = [corner[0] as f32 * w, corner[1] as f32 * h];
        let color = if index < snap.calibration_completed {
            GREEN
        } else {
            CYAN
        };
        shape = circle(shape, center, 14.0, color.alpha(0.4));
        shape = shape.line(
            [center[0] - 22.0, center[1]],
            [center[0] + 22.0, center[1]],
            2.0,
            LineCap::Butt,
            color,
        );
        shape = shape.line(
            [center[0], center[1] - 22.0],
            [center[0], center[1] + 22.0],
            2.0,
            LineCap::Butt,
            color,
        );
    }
    if let Some(target) = snap.calibration_target {
        let center = [target[0] as f32 * w, target[1] as f32 * h];
        shape = circle(shape, center, 26.0, PINK.alpha(0.35));
        shape = shape.line(
            [center[0] - 32.0, center[1]],
            [center[0] + 32.0, center[1]],
            3.0,
            LineCap::Butt,
            PINK,
        );
        shape = shape.line(
            [center[0], center[1] - 32.0],
            [center[0], center[1] + 32.0],
            3.0,
            LineCap::Butt,
            TEXT,
        );
    }
    let bar_width = (w * 0.4) as f64;
    let progress = (snap.calibration_progress.clamp(0.0, 1.0) * bar_width) as f32;
    shape = shape.rect(
        [
            (w - bar_width as f32) / 2.0,
            h - 40.0,
            bar_width as f32,
            8.0,
        ],
        MUTED.alpha(0.3),
    );
    shape = shape.rect(
        [(w - bar_width as f32) / 2.0, h - 40.0, progress, 8.0],
        CYAN,
    );
    if snap.calibration_flash > 0.0 {
        shape = shape.rect([0.0, 0.0, w, h], GREEN.alpha(snap.calibration_flash * 0.35));
    }
    shape
}

fn polygon(center: [f32; 2], radius: f32, sides: usize) -> Vec<[f32; 2]> {
    (0..sides)
        .map(|index| {
            let angle = index as f32 / sides as f32 * std::f32::consts::TAU;
            [
                center[0] + angle.cos() * radius,
                center[1] + angle.sin() * radius,
            ]
        })
        .collect()
}

fn circle(shape: Shape, center: [f32; 2], radius: f32, color: rune::Color) -> Shape {
    shape.fill(polygon(center, radius, 18), color)
}

fn hud(snap: &ProjectionSnapshot) -> El {
    let mut content = col()
        .gap(2.0)
        .fill(BG.alpha(0.78))
        .border(1.0, CYAN.alpha(0.35))
        .radius(10.0)
        .px(12.0)
        .py(8.0)
        .absolute(16.0, 16.0)
        .child(
            text(format!(
                "DIXI  {}  {}",
                snap.status.label(),
                snap.scene.label()
            ))
            .font(mono())
            .color(TEXT),
        );
    content = content.child(
        text(format!(
            "{:.0} fps  p50 {:.1} ms  p95 {:.1} ms  drops {}  {}",
            snap.fps, snap.inference_ms, snap.p95_ms, snap.dropped, snap.provider
        ))
        .font(mono())
        .color(if snap.inference_ms > 25.0 {
            AMBER
        } else {
            MUTED
        }),
    );
    if snap.inference_ms > 25.0 {
        content = content.child(
            text("slow inference: face paused")
                .font(mono())
                .color(AMBER),
        );
    }
    if let Some(face) = &snap.face
        && !snap.calibrating
    {
        let mut ranked: Vec<_> = face
            .expressions
            .iter()
            .filter(|expression| expression.score > 0.5)
            .collect();
        ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
        let expressions: Vec<String> = ranked
            .into_iter()
            .take(3)
            .map(|expression| format!("{} {:.2}", expression.name, expression.score))
            .collect();
        if !expressions.is_empty() {
            content = content.child(text(expressions.join("  ")).font(mono()).color(MUTED));
        }
    }
    content
}

fn debug_panel(snap: &ProjectionSnapshot) -> El {
    let mut panel = col()
        .gap(2.0)
        .fill(BG.alpha(0.9))
        .border(1.0, CYAN.alpha(0.4))
        .radius(10.0)
        .px(12.0)
        .py(10.0)
        .absolute(16.0, 92.0)
        .child(text("DEBUG CONSOLE").font(mono()).color(CYAN));
    for line in &snap.metrics_lines {
        panel = panel.child(text(line.clone()).font(mono()).color(TEXT));
    }
    for line in &snap.logs {
        panel = panel.child(text(line.clone()).font(mono()).color(MUTED));
    }
    if snap.logs.is_empty() {
        panel = panel.child(text("no source").font(mono()).color(MUTED));
    }
    panel
}
