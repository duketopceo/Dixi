//! Control sidebar view.

use rune::{Cx, El, col, row, text};

use crate::views::{BG, BORDER, CYAN, MUTED, PANEL, TEXT, body, heading, mono, summary};
use crate::windows::{ControlAction, WindowState};

/// Renders the fixed-width control sidebar.
pub fn view(state: &WindowState, _cx: &mut Cx<WindowState>) -> El {
    render(state)
}

/// Builds the control sidebar from one engine snapshot.
pub fn render(state: &WindowState) -> El {
    let Some(engine) = state.lock_engine() else {
        return col()
            .fill(BG)
            .px(16.0)
            .py(16.0)
            .child(text("Dixi control unavailable"));
    };
    let state_ref = &engine.state;
    let (fps, p50_ms, p95_ms, dropped) = summary(state_ref);
    let cameras = engine.cameras.len();
    let selected_camera = engine
        .settings
        .camera_id
        .clone()
        .unwrap_or_else(|| "auto".into());
    let monitor = state
        .monitor
        .as_ref()
        .map_or_else(|| "primary".to_string(), |info| info.name.clone());
    let mut root = col()
        .fill(BG)
        .w_full()
        .h_full()
        .px(16.0)
        .py(14.0)
        .gap(10.0)
        .child(text("DIXI").font(heading()).color(TEXT))
        .child(
            row()
                .gap(8.0)
                .child(text(state_ref.status.label()).font(body()).color(CYAN))
                .child(
                    text(format!("{} fps", fps as u32))
                        .font(mono())
                        .color(MUTED),
                ),
        )
        .child(
            text(format!(
                "p50 {:.1} ms  p95 {:.1} ms  drops {}  {}",
                p50_ms,
                p95_ms,
                dropped,
                state_ref.provider.as_str()
            ))
            .font(mono())
            .color(MUTED),
        );
    if let Some(error) = &state_ref.error {
        root = root.child(text(error.clone()).font(body()).color(super::PINK));
    }
    root = root.child(section("TRACKING"));
    root = root.child(
        row()
            .gap(6.0)
            .child(button(
                "start".to_string(),
                ControlAction::StartCamera,
                true,
                state_ref.status.is_running(),
            ))
            .child(button(
                "stop".to_string(),
                ControlAction::StopCamera,
                true,
                !state_ref.status.is_running(),
            )),
    );
    root = root.child(
        row()
            .gap(6.0)
            .child(button(
                "camera".to_string(),
                ControlAction::CycleCamera,
                true,
                false,
            ))
            .child(
                text(format!("{selected_camera} ({cameras})"))
                    .font(mono())
                    .color(MUTED),
            ),
    );
    root = root.child(
        row()
            .gap(6.0)
            .child(text("monitor").font(mono()).color(MUTED))
            .child(text(monitor).font(mono()).color(TEXT)),
    );
    root = root.child(section("SCENES"));
    let running = state_ref.status.is_running();
    root = root.child(
        row()
            .gap(6.0)
            .child(button(
                "shapes".to_string(),
                ControlAction::SceneShapes,
                running,
                false,
            ))
            .child(button(
                "draw".to_string(),
                ControlAction::SceneDraw,
                running,
                true,
            )),
    );
    root = root.child(
        row()
            .gap(6.0)
            .child(button(
                "launcher".to_string(),
                ControlAction::ToggleLauncher,
                true,
                state_ref.launcher_open,
            ))
            .child(button(
                "debug".to_string(),
                ControlAction::ToggleDebug,
                true,
                state_ref.debug_console,
            )),
    );
    if state_ref.launcher_open {
        root = root.child(crate::views::launcher::view(running, state_ref.scene));
    }
    root = root.child(section("CALIBRATION"));
    if engine.calibration.is_calibrating() {
        root = root.child(
            text(format!(
                "corner {}/4  {:.0}%",
                engine.calibration.completed_corners(),
                engine.calibration.progress() * 100.0
            ))
            .font(mono())
            .color(CYAN),
        );
        root = root.child(button(
            "cancel".to_string(),
            ControlAction::CancelCalibration,
            true,
            false,
        ));
    } else {
        let saved = if engine.calibration.saved().is_some() {
            "saved"
        } else {
            "none"
        };
        root = root.child(text(format!("profile: {saved}")).font(mono()).color(MUTED));
        root = root.child(
            row()
                .gap(6.0)
                .child(button(
                    "calibrate".to_string(),
                    ControlAction::StartCalibration,
                    true,
                    false,
                ))
                .child(button(
                    "clear".to_string(),
                    ControlAction::ClearCalibration,
                    engine.calibration.saved().is_some(),
                    false,
                )),
        );
    }
    root = root.child(section("OVERLAYS"));
    root = root.child(
        row()
            .gap(6.0)
            .child(button(
                "face".to_string(),
                ControlAction::ToggleFaceOverlay,
                true,
                state_ref.face_overlay,
            ))
            .child(button(
                "hands".to_string(),
                ControlAction::ToggleLandmarks,
                true,
                state_ref.overlays.landmarks,
            ))
            .child(button(
                "grid".to_string(),
                ControlAction::ToggleGrid,
                true,
                state_ref.overlays.homography_grid,
            )),
    );
    if state_ref.calibrating {
        let panel = crate::views::wizard::PanelState::from_calibration(&engine.calibration);
        root = root.child(crate::views::wizard::control_panel(panel));
    }
    root.child(
        col()
            .gap(2.0)
            .child(
                text("keys: C calibrate  M menu  D debug  Esc back")
                    .font(mono())
                    .color(MUTED),
            )
            .child(
                text("1 shapes  2 draw  F face  L landmarks  G grid")
                    .font(mono())
                    .color(MUTED),
            ),
    )
}

fn section(title: &str) -> El {
    text(title.to_string()).font(mono()).color(MUTED)
}

fn button(label: String, action: ControlAction, enabled: bool, active: bool) -> El {
    let fill = if active { CYAN.alpha(0.25) } else { PANEL };
    let mut element = text(label)
        .font(mono())
        .color(if enabled { TEXT } else { MUTED })
        .fill(fill)
        .border(1.0, BORDER)
        .radius(7.0)
        .px(10.0)
        .py(6.0)
        .focusable(enabled);
    if enabled {
        element = element.on_press(move |window: &mut WindowState| window.apply_action(action));
    }
    element
}
