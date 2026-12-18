//! `libretro_vulkan.h`, declared with `ash`'s types.
//!
//! `libretro-core` covers `libretro.h` alone.
#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_uint, c_void};

use ash::vk;

pub const RETRO_HW_RENDER_INTERFACE_VULKAN_VERSION: c_uint = 5;
pub const RETRO_HW_RENDER_CONTEXT_NEGOTIATION_INTERFACE_VULKAN_VERSION: c_uint = 2;

/// A `retro_hw_render_context_negotiation_interface_type`.
pub const RETRO_HW_RENDER_CONTEXT_NEGOTIATION_INTERFACE_VULKAN: c_int = 0;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct retro_vulkan_image {
    pub image_view: vk::ImageView,
    pub image_layout: vk::ImageLayout,
    pub create_info: vk::ImageViewCreateInfo<'static>,
}

pub type retro_vulkan_set_image_t = Option<
    unsafe extern "C" fn(
        handle: *mut c_void,
        image: *const retro_vulkan_image,
        num_semaphores: u32,
        semaphores: *const vk::Semaphore,
        src_queue_family: u32,
    ),
>;
pub type retro_vulkan_get_sync_index_t = Option<unsafe extern "C" fn(handle: *mut c_void) -> u32>;
pub type retro_vulkan_get_sync_index_mask_t = Option<unsafe extern "C" fn(handle: *mut c_void) -> u32>;
pub type retro_vulkan_set_command_buffers_t =
    Option<unsafe extern "C" fn(handle: *mut c_void, num_cmd: u32, cmd: *const vk::CommandBuffer)>;
pub type retro_vulkan_wait_sync_index_t = Option<unsafe extern "C" fn(handle: *mut c_void)>;
pub type retro_vulkan_lock_queue_t = Option<unsafe extern "C" fn(handle: *mut c_void)>;
pub type retro_vulkan_unlock_queue_t = Option<unsafe extern "C" fn(handle: *mut c_void)>;
pub type retro_vulkan_set_signal_semaphore_t =
    Option<unsafe extern "C" fn(handle: *mut c_void, semaphore: vk::Semaphore)>;

pub type retro_vulkan_get_application_info_t = Option<unsafe extern "C" fn() -> *const vk::ApplicationInfo<'static>>;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct retro_vulkan_context {
    pub gpu: vk::PhysicalDevice,
    pub device: vk::Device,
    pub queue: vk::Queue,
    pub queue_family_index: u32,
    pub presentation_queue: vk::Queue,
    pub presentation_queue_family_index: u32,
}

pub type retro_vulkan_create_device_t = Option<
    unsafe extern "C" fn(
        context: *mut retro_vulkan_context,
        instance: vk::Instance,
        gpu: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
        get_instance_proc_addr: Option<vk::PFN_vkGetInstanceProcAddr>,
        required_device_extensions: *mut *const c_char,
        num_required_device_extensions: c_uint,
        required_device_layers: *mut *const c_char,
        num_required_device_layers: c_uint,
        required_features: *const vk::PhysicalDeviceFeatures,
    ) -> bool,
>;
pub type retro_vulkan_destroy_device_t = Option<unsafe extern "C" fn()>;

pub type retro_vulkan_create_instance_wrapper_t =
    Option<unsafe extern "C" fn(opaque: *mut c_void, create_info: *const vk::InstanceCreateInfo) -> vk::Instance>;
pub type retro_vulkan_create_instance_t = Option<
    unsafe extern "C" fn(
        get_instance_proc_addr: Option<vk::PFN_vkGetInstanceProcAddr>,
        app: *const vk::ApplicationInfo,
        create_instance_wrapper: retro_vulkan_create_instance_wrapper_t,
        opaque: *mut c_void,
    ) -> vk::Instance,
>;

pub type retro_vulkan_create_device_wrapper_t = Option<
    unsafe extern "C" fn(
        gpu: vk::PhysicalDevice,
        opaque: *mut c_void,
        create_info: *const vk::DeviceCreateInfo,
    ) -> vk::Device,
>;
pub type retro_vulkan_create_device2_t = Option<
    unsafe extern "C" fn(
        context: *mut retro_vulkan_context,
        instance: vk::Instance,
        gpu: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
        get_instance_proc_addr: Option<vk::PFN_vkGetInstanceProcAddr>,
        create_device_wrapper: retro_vulkan_create_device_wrapper_t,
        opaque: *mut c_void,
    ) -> bool,
>;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct retro_hw_render_context_negotiation_interface_vulkan {
    pub interface_type: c_int,
    pub interface_version: c_uint,
    pub get_application_info: retro_vulkan_get_application_info_t,
    pub create_device: retro_vulkan_create_device_t,
    pub destroy_device: retro_vulkan_destroy_device_t,
    /// Read by the frontend only if `interface_version` is at least 2.
    pub create_instance: retro_vulkan_create_instance_t,
    /// Read by the frontend only if `interface_version` is at least 2.
    pub create_device2: retro_vulkan_create_device2_t,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct retro_hw_render_interface_vulkan {
    pub interface_type: c_int,
    pub interface_version: c_uint,
    pub handle: *mut c_void,
    pub instance: vk::Instance,
    pub gpu: vk::PhysicalDevice,
    pub device: vk::Device,
    pub get_device_proc_addr: Option<vk::PFN_vkGetDeviceProcAddr>,
    pub get_instance_proc_addr: Option<vk::PFN_vkGetInstanceProcAddr>,
    pub queue: vk::Queue,
    pub queue_index: c_uint,
    pub set_image: retro_vulkan_set_image_t,
    pub get_sync_index: retro_vulkan_get_sync_index_t,
    pub get_sync_index_mask: retro_vulkan_get_sync_index_mask_t,
    pub set_command_buffers: retro_vulkan_set_command_buffers_t,
    pub wait_sync_index: retro_vulkan_wait_sync_index_t,
    pub lock_queue: retro_vulkan_lock_queue_t,
    pub unlock_queue: retro_vulkan_unlock_queue_t,
    pub set_signal_semaphore: retro_vulkan_set_signal_semaphore_t,
}
