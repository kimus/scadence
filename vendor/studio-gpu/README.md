# Scadence Studio GPU renderer

This is the native product-image path tracer from SolidCraft v0.77.0 (`9f5429a56d39794717010ffa9141cbd9dfb0bf26`), under MIT OR Apache-2.0. It contains only the `crates/gpu/src/path` implementation needed by Studio, not SolidCraft's desktop or modeling UI. The other SolidCraft crates still come from the pinned Git dependency.

Scadence's changes are the procedural build-Z normal effect in `path.wgsl`, the corresponding per-image phase uniform, and the standalone crate boundary. The executor is used only for Studio's printed finish. `scripts/studio-probe` contains the original opt-in material experiment. When updating the pin, rebase the GPU changes and rerun the opaque/transmissive comparisons. Do not repurpose `studio_weights.w`, which must remain zero for precise glass arithmetic.
