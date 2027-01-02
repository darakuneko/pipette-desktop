//! Making what a window is drawn with.

use std::fmt::Debug;

use anyhow::Context as _;
use gpui_renderer_wgpu::{
    CompositorGpuHint, GpuContext, WgpuContext, WgpuRenderer, WgpuSurfaceConfig, wgpu,
};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

/// [`WgpuRenderer::new`], with the connection to the GPU made through Vulkan alone where that
/// works. The renderer's own also starts OpenGL, whose driver takes some 15 MB and is never
/// unloaded.
pub(crate) fn new_renderer<W>(
    gpu_context: GpuContext,
    window: &W,
    config: WgpuSurfaceConfig,
    compositor_gpu: Option<CompositorGpuHint>,
) -> anyhow::Result<WgpuRenderer>
where
    W: HasWindowHandle + HasDisplayHandle + Debug + Send + Sync + Clone + 'static,
{
    if gpu_context.borrow().is_none() {
        match vulkan_context(window, &config, compositor_gpu) {
            Ok(context) => *gpu_context.borrow_mut() = Some(context),
            Err(err) => log::info!("Vulkan alone cannot draw the window: {err:#}"),
        }
    }
    WgpuRenderer::new(gpu_context, window, config, compositor_gpu)
}

/// A connection to a hardware GPU through Vulkan.
fn vulkan_context<W>(
    window: &W,
    config: &WgpuSurfaceConfig,
    compositor_gpu: Option<CompositorGpuHint>,
) -> anyhow::Result<WgpuContext>
where
    W: HasWindowHandle + HasDisplayHandle + Debug + Send + Sync + Clone + 'static,
{
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        flags: wgpu::InstanceFlags::default(),
        backend_options: wgpu::BackendOptions::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: Some(Box::new(window.clone())),
    });
    let raw_window_handle = window.window_handle().context("no window handle")?.as_raw();
    // SAFETY: the window outlives the surface, which is gone when this returns.
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: None,
            raw_window_handle,
        })
    }?;
    WgpuContext::new_rejecting_software(instance, &surface, config, compositor_gpu)
}
