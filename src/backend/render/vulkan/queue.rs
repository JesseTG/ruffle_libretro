//! Shares the frontend's `VkQueue`, which its video thread may be using at the same time.
//!
//! The core never submits anything itself. wgpu does, so its Vulkan functions have to take the frontend's lock.

use std::sync::{Mutex, PoisonError};

use ash::vk;

use super::render_interface::VulkanRenderInterface;

/// What [`queue_submit`] and [`queue_wait_idle`] need.
#[derive(Clone, Copy)]
struct LockedQueue {
    interface: VulkanRenderInterface,
    submit: vk::PFN_vkQueueSubmit,
    wait_idle: vk::PFN_vkQueueWaitIdle,
}

// SAFETY: libretro_vulkan.h lets any thread submit to the queue, and so lock it.
unsafe impl Send for LockedQueue {}

/// A static, because Vulkan passes those functions nothing but the queue.
///
/// Every new device replaces it, even if the frontend kept the core loaded since the last game.
/// It outlives its device, because wgpu waits for its queue as it goes away.
static LOCKED_QUEUE: Mutex<Option<LockedQueue>> = Mutex::new(None);

impl LockedQueue {
    fn get() -> Self {
        LOCKED_QUEUE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .expect("load_device should've set LOCKED_QUEUE")
    }
}

/// Loads the frontend's `VkDevice`, with a lock around the functions that use a queue.
pub(super) unsafe fn load_device(instance: &ash::Instance, interface: &VulkanRenderInterface) -> ash::Device {
    let device = ash::Device::load(instance.fp_v1_0(), interface.device());
    let mut functions = device.fp_v1_0().clone();

    *LOCKED_QUEUE.lock().unwrap_or_else(PoisonError::into_inner) = Some(LockedQueue {
        interface: *interface,
        submit: functions.queue_submit,
        wait_idle: functions.queue_wait_idle,
    });
    functions.queue_submit = queue_submit;
    functions.queue_wait_idle = queue_wait_idle;

    ash::Device::from_parts_1_3(
        device.handle(),
        functions,
        device.fp_v1_1().clone(),
        device.fp_v1_2().clone(),
        device.fp_v1_3().clone(),
    )
}

unsafe extern "system" fn queue_submit(
    queue: vk::Queue,
    submit_count: u32,
    submits: *const vk::SubmitInfo<'_>,
    fence: vk::Fence,
) -> vk::Result {
    let locked = LockedQueue::get();
    locked.interface.lock_queue();
    let result = (locked.submit)(queue, submit_count, submits, fence);
    locked.interface.unlock_queue();
    result
}

unsafe extern "system" fn queue_wait_idle(queue: vk::Queue) -> vk::Result {
    let locked = LockedQueue::get();
    locked.interface.lock_queue();
    let result = (locked.wait_idle)(queue);
    locked.interface.unlock_queue();
    result
}
