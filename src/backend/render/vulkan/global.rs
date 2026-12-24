#[cfg(debug_assertions)]
use ash::ext;
use ash::vk;

// TODO: Should I put these behind locks?

pub(super) static mut APPLICATION_INFO: Option<vk::ApplicationInfo<'static>> = None;
pub(super) static mut ENTRY: Option<ash::Entry> = None;
pub(super) static mut INSTANCE: Option<wgpu::Instance> = None;

// We can't make DEVICE a wgpu::Device because Ruffle's `Descriptors`
// will want to take ownership of it.
pub(super) static mut DEVICE: Option<ash::Device> = None;

#[cfg(debug_assertions)]
pub(super) static mut DEBUG_UTILS: Option<ext::debug_utils::Instance> = None;
