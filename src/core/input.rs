use libretro::{ControllerDescription, ControllerDevice, ControllerInfo, InputDescriptor, JoypadButton, MouseButton};

pub fn input_descriptors() -> [InputDescriptor; 6] {
    [
        InputDescriptor::new(0u32, ControllerDevice::Keyboard, 0u32, JoypadButton::Up, "Up Key"),
        InputDescriptor::new(0u32, ControllerDevice::Keyboard, 0u32, JoypadButton::Down, "Down Key"),
        InputDescriptor::new(0u32, ControllerDevice::Keyboard, 0u32, JoypadButton::Left, "Left Key"),
        InputDescriptor::new(0u32, ControllerDevice::Keyboard, 0u32, JoypadButton::Right, "Right Key"),
        InputDescriptor::mouse(0u32, MouseButton::Left, "Left Mouse Button"),
        InputDescriptor::mouse(0u32, MouseButton::Right, "Right Mouse Button"),
    ]
}

// TODO: Add a Keyboard subclass with just the supported keys
/// One entry per port.
pub fn controller_info() -> [ControllerInfo; 1] {
    [ControllerInfo::new([
        ControllerDescription::new("Keyboard", ControllerDevice::Keyboard),
        ControllerDescription::new("Mouse", ControllerDevice::Mouse),
        ControllerDescription::new("Pointer", ControllerDevice::Pointer),
    ])]
}
