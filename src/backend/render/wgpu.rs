use ruffle_render_wgpu::wgpu_profiler::GpuProfiler;
use wgpu::InstanceFlags;

/// What wgpu wants of an instance.
pub const INSTANCE_FLAGS: InstanceFlags = if cfg!(debug_assertions) {
    InstanceFlags::VALIDATION.union(InstanceFlags::DEBUG)
} else {
    InstanceFlags::empty()
};

/// Mirrors the private `request_device` in `ruffle_render_wgpu`.
pub fn required_limits(
    adapter_limits: &wgpu::Limits,
    adapter_features: wgpu::Features,
) -> (wgpu::Limits, wgpu::Features) {
    // We start off with the lowest limits we actually need - basically GL-ES 3.0
    let mut limits = wgpu::Limits::downlevel_webgl2_defaults();
    // Then we increase parts of it to the maximum supported by the adapter, to take advantage of
    // more powerful hardware or capabilities
    limits = limits.using_resolution(adapter_limits.clone());
    limits = limits.using_alignment(adapter_limits.clone());
    limits.max_uniform_buffer_binding_size = adapter_limits.max_uniform_buffer_binding_size;
    limits.max_inter_stage_shader_variables = adapter_limits.max_inter_stage_shader_variables;
    limits.max_color_attachments = 4;

    let optional_features = wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
        | wgpu::Features::TEXTURE_COMPRESSION_BC
        | wgpu::Features::FLOAT32_FILTERABLE
        | GpuProfiler::ALL_WGPU_TIMER_FEATURES;

    (limits, optional_features & adapter_features)
}
