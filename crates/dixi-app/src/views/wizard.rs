//! Calibration wizard instructions and control preview.

use rune::{col, text};

use crate::views::{CYAN, MUTED, PINK, TEXT, body, mono};
use crate::windows::{ControlAction, WindowState};

/// Renders the calibration instruction panel for the control sidebar.
pub fn control_panel(state: &WindowState) -> rune::El {
    let Some(engine) = state.lock_engine() else {
        return col();
    };
    let calibrating = engine.calibration.is_calibrating();
    let completed = engine.calibration.completed_corners();
    let progress = engine.calibration.progress();
    let dwell = engine.calibration.dwell_progress();
    let next = engine.calibration.target_index();
    drop(engine);
    let instruction = match next {
        0 => "Point your right hand at the top-left target.",
        1 => "Move to the top-right target.",
        2 => "Move to the bottom-right target.",
        3 => "Move to the bottom-left target.",
        _ => "Hold still while calibration finishes.",
    };
    if !calibrating {
        return col()
            .gap(6.0)
            .child(
                text("Calibration maps camera space to your projector.")
                    .font(body())
                    .color(TEXT),
            )
            .child(
                text("Press C or Calibrate to start.")
                    .font(mono())
                    .color(MUTED),
            );
    }
    col()
        .gap(6.0)
        .child(
            text(format!("Target {}/4", (next + 1).min(4)))
                .font(body())
                .color(CYAN),
        )
        .child(text(instruction).font(body()).color(TEXT))
        .child(
            text(format!(
                "Progress {:.0}%  dwell {:.0}%",
                progress * 100.0,
                dwell * 100.0
            ))
            .font(mono())
            .color(MUTED),
        )
        .child(
            text(format!("Completed corners: {completed}"))
                .font(mono())
                .color(MUTED),
        )
        .child(
            text("Hold each pinch still, then release.")
                .font(mono())
                .color(MUTED),
        )
        .child(
            text("Cancel".to_string())
                .font(mono())
                .color(PINK)
                .focusable(true)
                .on_press(|window: &mut WindowState| {
                    window.apply_action(ControlAction::CancelCalibration)
                }),
        )
}
