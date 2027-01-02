//! SolidCraft's pinned GPU product path tracer, isolated from the modeling viewport.
#[rustfmt::skip]
pub mod path;

// Render-only body name marker; like __render_stage__, this never enters a model.
pub const SMOOTH_SURFACE_PREFIX: &str = "__studio_smooth__/";
pub use solidcraft_viewport::{
    Camera,
    surface::{OpaqueSurface, srgb8_to_linear},
};

mod env {
    use solidcraft_viewport_gpu::select::Policy;

    pub fn policy() -> Result<Policy, String> {
        std::env::var("SOLIDCRAFT_GPU")
            .ok()
            .map_or(Ok(Policy::Auto), |value| {
                Policy::parse(&value)
                    .ok_or_else(|| format!("Invalid SOLIDCRAFT_GPU device policy: {value}"))
            })
    }
}
