//! Launcher overlay drawing.

use rune::{col, row, text};

use crate::state::SceneId;
use crate::views::{BG, BORDER, CYAN, MUTED, TEXT, body, mono};
use crate::windows::{ControlAction, WindowState};

/// Projection launcher cards. They stay muted and inert until tracking runs.
pub fn projection_overlay(running: bool, active: SceneId) -> rune::El {
    let fill = if running {
        CYAN.alpha(0.16)
    } else {
        MUTED.alpha(0.08)
    };
    let border = if running { CYAN } else { MUTED };
    let color = if running { TEXT } else { MUTED };
    let card_el = |title: &str, scene: SceneId| {
        let selected = active == scene;
        text(format!(
            "{title}\n{}",
            if running {
                if selected {
                    "selected"
                } else {
                    "pinch to open"
                }
            } else {
                "waiting for tracking"
            }
        ))
        .font(mono())
        .color(color)
        .fill(if selected { CYAN.alpha(0.25) } else { fill })
        .border(2.0, border)
        .radius(12.0)
        .size(384.0, 230.0)
        .px(24.0)
        .py(24.0)
    };
    row()
        .w_full()
        .h_full()
        .center()
        .gap(128.0)
        .absolute(0.0, 0.0)
        .child(card_el("SHAPES", SceneId::Shapes))
        .child(card_el("DRAW", SceneId::Draw))
}

/// Launcher chrome shown in the control sidebar.
pub fn view(state: &WindowState) -> rune::El {
    let Some(engine) = state.lock_engine() else {
        return col();
    };
    let running = engine.state.status.is_running();
    let scene = engine.state.scene;
    drop(engine);
    col()
        .gap(8.0)
        .child(text("Choose a scene").font(body()).color(TEXT))
        .child(
            text("Hold a pinch over a card to open it.")
                .font(mono())
                .color(MUTED),
        )
        .child(
            row()
                .gap(8.0)
                .child(card(
                    "SHAPES",
                    SceneId::Shapes,
                    running,
                    scene == SceneId::Shapes,
                ))
                .child(card("DRAW", SceneId::Draw, running, scene == SceneId::Draw)),
        )
}

fn card(title: &str, scene: SceneId, running: bool, active: bool) -> rune::El {
    let action = match scene {
        SceneId::Shapes => ControlAction::SceneShapes,
        SceneId::Draw => ControlAction::SceneDraw,
    };
    let fill = if active { CYAN.alpha(0.25) } else { BG };
    let color = if running { TEXT } else { MUTED };
    let mut element = text(format!(
        "{title}\n{}",
        if running { "open" } else { "waiting" }
    ))
    .font(mono())
    .color(color)
    .fill(fill)
    .border(1.0, BORDER)
    .radius(8.0)
    .px(12.0)
    .py(10.0)
    .focusable(running);
    if running {
        element = element.on_press(move |window: &mut WindowState| window.apply_action(action));
    }
    element
}
