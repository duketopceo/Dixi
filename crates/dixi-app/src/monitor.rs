//! Monitor discovery model and projection window placement.

use serde::{Deserialize, Serialize};

/// One monitor as reported by the platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub position: [i32; 2],
    pub size: [u32; 2],
    pub primary: bool,
}

/// Physical placement for the projection window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub position: (i32, i32),
    pub size: (u32, u32),
}

/// Selects the monitor requested by index or falls back to the primary/first display.
pub fn select_monitor(monitors: &[MonitorInfo], requested: Option<usize>) -> Option<&MonitorInfo> {
    if let Some(index) = requested
        && let Some(found) = monitors.iter().find(|monitor| monitor.index == index)
    {
        return Some(found);
    }
    monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or_else(|| monitors.first())
}

/// Computes the borderless fullscreen projection placement for a monitor.
pub fn projection_placement(monitor: &MonitorInfo) -> Placement {
    Placement {
        position: (monitor.position[0], monitor.position[1]),
        size: (monitor.size[0], monitor.size[1]),
    }
}

/// Control window is a fixed-width sidebar anchored to the right of the projection window.
pub const CONTROL_WIDTH: f32 = 380.0;
pub const CONTROL_HEIGHT: f32 = 720.0;

/// Anchors the control window inside the selected monitor's bounds.
pub fn control_position(monitor: &MonitorInfo) -> (i32, i32) {
    let max_x = monitor.position[0] + i32::try_from(monitor.size[0]).unwrap_or(i32::MAX)
        - CONTROL_WIDTH as i32;
    let max_y = monitor.position[1] + i32::try_from(monitor.size[1]).unwrap_or(i32::MAX)
        - CONTROL_HEIGHT as i32;
    (
        max_x.max(monitor.position[0]),
        max_y.max(monitor.position[1]),
    )
}
