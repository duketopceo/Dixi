# Scenes

A scene owns one concern: turn tracking cursors into a render model. `dixi-core` defines the contract. The app selects a scene and paints its model onto the projection.

## Contract

`Scene::reduce` receives a `SceneFrame` with normalized projector cursors, an optional face state, and elapsed seconds. It returns a serializable model. `Scene::reset` clears state. Reducers are pure and deterministic: no clocks, no cameras, no rendering, no global state.

`CursorState` carries the hand, projector position, pinch flag, and gesture. Draw uses pinch to paint, open hand to lift, and fist to clear. Shapes uses pinch to grab and release, and hand motion to move or scale.

## View rules

Views read a snapshot under the engine lock, then drop the lock before building elements. Control controls are focusable only in the control window. Projection overlays never take focus. Missing hands hide their cursor.

## Example scene

This complete dot scene records a point for each pinch start and returns those points as its model. It lives beside a matching view in the app when contributed.

```rust
use dixi_core::scene::{CursorState, Hand, Scene, SceneFrame};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dot {
    pub hand: Hand,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DotsModel {
    pub dots: Vec<Dot>,
    pub cursors: Vec<CursorState>,
}

#[derive(Default)]
pub struct DotsScene {
    dots: Vec<Dot>,
    was_pinching: [bool; 2],
}

impl Scene for DotsScene {
    type Model = DotsModel;

    fn reduce(&mut self, frame: &SceneFrame<'_>) -> Self::Model {
        let mut seen = [false; 2];
        for cursor in frame.cursors {
            let slot = match cursor.hand {
                Hand::Left => 0,
                Hand::Right => 1,
            };
            if cursor.pinching && !self.was_pinching[slot] {
                self.dots.push(Dot {
                    hand: cursor.hand,
                    x: cursor.position.x,
                    y: cursor.position.y,
                });
            }
            seen[slot] = true;
            self.was_pinching[slot] = cursor.pinching;
        }
        for (slot, present) in seen.iter().enumerate() {
            if !present {
                self.was_pinching[slot] = false;
            }
        }
        DotsModel {
            dots: self.dots.clone(),
            cursors: frame.cursors.to_vec(),
        }
    }

    fn reset(&mut self) {
        self.dots.clear();
        self.was_pinching = [false; 2];
    }
}
```

The view maps `dots` to filled circles at normalized positions. Cursors come from the model, never from global tracking state.
