//! Shares the frontend's `VkQueue`, which its video thread may be using at the same time.
//!
//! The core never submits anything itself. wgpu does, so its Vulkan functions have to take the frontend's lock.

use ash::vk;

use super::global;
use super::render_interface::VulkanRenderInterface;

/// What [`queue_submit`] and [`queue_wait_idle`] need.
#[derive(Clone, Copy)]
pub(super) struct LockedQueue {
    interface: VulkanRenderInterface,
    submit: vk::PFN_vkQueueSubmit,
    wait_idle: vk::PFN_vkQueueWaitIdle,
}

/// Loads the frontend's `VkDevice`, with a lock around the functions that use a queue.
pub(super) unsafe fn load_device(instance: &ash::Instance, interface: &VulkanRenderInterface) -> ash::Device {
    let device = ash::Device::load(instance.fp_v1_0(), interface.device());
    let mut functions = device.fp_v1_0().clone();

    global::QUEUE = Some(LockedQueue {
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
    let locked = global::QUEUE.expect("load_device should've set QUEUE");
    locked.interface.lock_queue();
    let result = (locked.submit)(queue, submit_count, submits, fence);
    locked.interface.unlock_queue();
    result
}

unsafe extern "system" fn queue_wait_idle(queue: vk::Queue) -> vk::Result {
    let locked = global::QUEUE.expect("load_device should've set QUEUE");
    locked.interface.lock_queue();
    let result = (locked.wait_idle)(queue);
    locked.interface.unlock_queue();
    result
}
