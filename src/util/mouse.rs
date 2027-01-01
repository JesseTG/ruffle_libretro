use euclid::{Point2D, Size2D, Vector2D, vec2};
use libretro::{MouseAxis, MouseButton as RetroMouseButton, MouseWheel, Runtime};
use ruffle_core::events::{MouseButton, MouseWheelDelta};

use super::math::Points;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub struct MouseState {
    pub position: Point2D<i16, Points>,
    pub delta: Vector2D<i16, Points>,
    pub button: Option<MouseButton>,
    pub wheel: Option<MouseWheelDelta>,
}

impl MouseState {
    /// Reads the mouse, which stays on a stage of this size.
    pub fn next_state(&self, stage: Size2D<u32, Points>, runtime: &Runtime<'_>) -> Self {
        let mouse_dx = runtime.mouse_axis(0u32, MouseAxis::X);
        let mouse_dy = runtime.mouse_axis(0u32, MouseAxis::Y);
        let mouse_left_button = runtime.mouse_button_pressed(0u32, RetroMouseButton::Left);
        let mouse_right_button = runtime.mouse_button_pressed(0u32, RetroMouseButton::Right);
        let mouse_middle_button = runtime.mouse_button_pressed(0u32, RetroMouseButton::Middle);
        let mouse_wheel_down = runtime.mouse_wheel_moved(0u32, MouseWheel::Down);
        let mouse_wheel_up = runtime.mouse_wheel_moved(0u32, MouseWheel::Up);

        let far_corner = Point2D::new(stage.width as i16, stage.height as i16);
        let delta = vec2(mouse_dx, mouse_dy);
        let new_position = (self.position + delta).clamp(Point2D::zero(), far_corner);

        Self {
            delta,
            position: new_position,
            button: if mouse_left_button {
                Some(MouseButton::Left)
            } else if mouse_right_button {
                Some(MouseButton::Right)
            } else if mouse_middle_button {
                Some(MouseButton::Middle)
            } else {
                None
            },
            wheel: if mouse_wheel_up {
                Some(MouseWheelDelta::Lines(1.0))
            } else if mouse_wheel_down {
                Some(MouseWheelDelta::Lines(-1.0))
            } else {
                None
            },
        }
    }
}
