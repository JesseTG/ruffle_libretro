use std::ffi::CStr;
use std::fmt::{Debug, Formatter};

use ash::StaticFn;
use ash::vk;
use ash::vk::{ExtensionProperties, LayerProperties};
use ruffle_render_wgpu::descriptors::Descriptors;
use wgpu::InstanceFlags;
use wgpu_core::api::Vulkan;
use wgpu_hal::{Api, ExposedAdapter, OpenDevice};

use crate::backend::render::wgpu::required_limits;

use super::queue::load_device;
use super::render_interface::VulkanRenderInterface;

pub type VulkanInstance = <Vulkan as Api>::Instance;
pub type VulkanDevice = <Vulkan as Api>::Device;
pub type VulkanPhysicalDevice = <Vulkan as Api>::Adapter;
pub type VulkanQueue = <Vulkan as Api>::Queue;
pub type VulkanPhysicalDeviceInfo = ExposedAdapter<Vulkan>;
pub type VulkanOpenDevice = OpenDevice<Vulkan>;

#[derive(Clone, Copy, Debug)]
pub(crate) struct QueueFamily(pub vk::QueueFamilyProperties, pub u32);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Queue(pub vk::Queue, pub u32);

#[derive(Clone, Copy, Debug)]
pub(crate) enum QueueFamilies {
    /// Represents a single VkQueue that supports graphics, compute, and present.
    Single(QueueFamily),
    Split {
        graphics_compute: QueueFamily,
        present: QueueFamily,
    },
    GraphicsComputeOnly(QueueFamily),
}

impl QueueFamilies {
    pub(crate) fn queue_family_index(&self) -> u32 {
        match self {
            Self::Single(q) => q.1,
            Self::Split { graphics_compute, .. } => graphics_compute.1,
            Self::GraphicsComputeOnly(q) => q.1,
        }
    }

    pub(crate) fn presentation_queue_family_index(&self) -> u32 {
        match self {
            Self::Single(q) => q.1,
            Self::Split { present, .. } => present.1,
            Self::GraphicsComputeOnly(_) => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Queues {
    /// Represents a single VkQueue that supports graphics, compute, and present.
    Single(Queue),
    Split {
        graphics_compute: Queue,
        present: Queue,
    },
    GraphicsComputeOnly(Queue),
}

impl Queues {
    pub(crate) unsafe fn new(device: &ash::Device, families: &QueueFamilies) -> Self {
        match families {
            QueueFamilies::Single(family) => {
                let queue = device.get_device_queue(family.1, 0);
                Self::Single(Queue(queue, 0))
            }
            QueueFamilies::Split {
                graphics_compute,
                present,
            } => {
                let graphics_compute = device.get_device_queue(graphics_compute.1, 0);
                let present = device.get_device_queue(present.1, 0);
                Self::Split {
                    graphics_compute: Queue(graphics_compute, 0),
                    present: Queue(present, 0),
                }
            }
            QueueFamilies::GraphicsComputeOnly(family) => {
                let queue = device.get_device_queue(family.1, 0);
                Self::GraphicsComputeOnly(Queue(queue, 0))
            }
        }
    }

    pub(crate) fn queue(&self) -> vk::Queue {
        match self {
            Self::Single(q) => q.0,
            Self::Split { graphics_compute, .. } => graphics_compute.0,
            Self::GraphicsComputeOnly(q) => q.0,
        }
    }

    pub(crate) fn presentation_queue(&self) -> vk::Queue {
        match self {
            Self::Single(q) => q.0,
            Self::Split { present, .. } => present.0,
            Self::GraphicsComputeOnly(_) => vk::Queue::null(),
        }
    }
}

pub(crate) struct PropertiesFormat<'a, T> {
    properties: &'a [T],
}

impl<'a, T> PropertiesFormat<'a, T> {
    pub fn new(properties: &'a [T]) -> Self {
        Self { properties }
    }
}

impl<'a> Debug for PropertiesFormat<'a, ExtensionProperties> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.properties.iter().map(|p| unsafe {
                let cstr = CStr::from_ptr(p.extension_name.as_ptr());
                format!("ExtensionProperties({cstr:?}, spec={})", p.spec_version)
            }))
            .finish()
    }
}

impl<'a> Debug for PropertiesFormat<'a, LayerProperties> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.properties.iter().map(|p| unsafe {
                let layer_name = CStr::from_ptr(p.layer_name.as_ptr());
                let description = CStr::from_ptr(p.description.as_ptr());
                format!(
                    "LayerProperties({layer_name:?}, description={description:?}, spec={}, implementation={})",
                    p.spec_version, p.implementation_version
                )
            }))
            .finish()
    }
}

pub fn get_android_sdk_version() -> anyhow::Result<u32> {
    #[cfg(not(target_os = "android"))]
    return Ok(0);

    #[cfg(target_os = "android")]
    return {
        let properties = android_system_properties::AndroidSystemProperties::new();
        // See: https://developer.android.com/reference/android/os/Build.VERSION_CODES
        if let Some(val) = properties.get("ro.build.version.sdk") {
            match val.parse::<u32>() {
                Ok(sdk_ver) => sdk_ver,
                Err(err) => {
                    log::error!("Couldn't parse Android's ro.build.version.sdk system property ({val}): {err}");
                    0
                }
            }
        } else {
            log::error!("Couldn't read Android's ro.build.version.sdk system property");
            0
        }
    };
}

/// What wgpu wants of an instance.
pub const INSTANCE_FLAGS: InstanceFlags = if cfg!(debug_assertions) {
    InstanceFlags::VALIDATION.union(InstanceFlags::DEBUG)
} else {
    InstanceFlags::empty()
};

/// Wraps the frontend's `VkInstance`, which `create_instance` made with the same extensions.
pub unsafe fn load_instance(
    get_instance_proc_addr: vk::PFN_vkGetInstanceProcAddr,
    instance: vk::Instance,
) -> anyhow::Result<VulkanInstance> {
    #[cfg(feature = "profiler")]
    profiling::scope!("util::load_instance");
    let static_fn = StaticFn { get_instance_proc_addr };

    unsafe {
        let entry = ash::Entry::from_static_fn(static_fn.clone());
        let instance = ash::Instance::load(&static_fn, instance);
        let driver_api_version = entry.try_enumerate_instance_version()?.unwrap_or(vk::API_VERSION_1_0);
        let extensions = VulkanInstance::desired_extensions(&entry, driver_api_version, INSTANCE_FLAGS)?;

        Ok(VulkanInstance::from_raw(
            entry,
            instance,
            driver_api_version,
            get_android_sdk_version()?,
            None,
            extensions,
            INSTANCE_FLAGS,
            Default::default(),
            false,                 // Whether NVIDIA's Optimus layer is there, which only `enumerate_adapters` asks.
            Some(Box::new(|| {})), // The frontend owns the VkInstance.
        )?)
    }
}

pub unsafe fn create_descriptors(
    instance: &wgpu::Instance,
    interface: &VulkanRenderInterface,
) -> anyhow::Result<Descriptors> {
    #[cfg(feature = "profiler")]
    profiling::scope!("util::create_descriptors");
    let instance_hal = instance.as_hal::<Vulkan>().unwrap();
    let shared_instance = instance_hal.shared_instance();
    let gpu = interface.gpu();

    let adapter = {
        #[cfg(feature = "profiler")]
        profiling::scope!("wgpu::Instance::expose_adapter");
        instance_hal
            .expose_adapter(gpu)
            .ok_or(anyhow::anyhow!("Failed to expose physical device {gpu:?}"))?
    };

    let (limits, features) = required_limits(&adapter.capabilities.limits, adapter.features);

    let open_device = unsafe {
        let device_extensions = adapter.adapter.required_device_extensions(features);

        #[cfg(feature = "profiler")]
        profiling::scope!("wgpu::ExposedAdapter<Vulkan>::device_from_raw");
        adapter.adapter.device_from_raw(
            load_device(shared_instance.raw_instance(), interface),
            Some(Box::new(|| {})), // The frontend owns the VkDevice.
            &device_extensions,
            features,
            &limits,
            &Default::default(),
            interface.queue_index(), // libretro_vulkan.h's queue_index is the queue family.
            0,
        )?
    };

    let adapter = unsafe {
        #[cfg(feature = "profiler")]
        profiling::scope!("wgpu::Instance::create_adapter_from_hal");
        instance.create_adapter_from_hal(adapter)
    };
    let (device, queue) = unsafe {
        #[cfg(feature = "profiler")]
        profiling::scope!("wgpu::Adapter::create_device_from_hal");
        adapter.create_device_from_hal(
            open_device,
            &wgpu::DeviceDescriptor {
                label: Some("Ruffle-Selected Device"),
                required_features: features,
                required_limits: limits,
                ..Default::default()
            },
        )?
    };

    #[cfg(feature = "profiler")]
    profiling::scope!("Descriptors::new");
    Ok(Descriptors::new(instance.clone(), adapter, device, queue))
}
