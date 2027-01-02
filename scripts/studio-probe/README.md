# Studio printed-material probe

This is a local experiment against SolidCraft v0.77.0 (`9f5429a56d39794717010ffa9141cbd9dfb0bf26`), not a Scadence build step. Use a disposable SolidCraft checkout at that revision. From the Scadence root:

```sh
scratch=$(mktemp -d)
SCADENCE_STUDIO_PROBE_SCENE="$scratch/scene.json" \
    cargo test --locked --release -p scadence --bin scadence capture_studio_probe_scene -- --ignored
git -C "$SOLIDCRAFT" apply "$PWD/scripts/studio-probe/solidcraft-v0.77.0.patch"
mkdir -p "$SOLIDCRAFT/crates/gpu/examples"
cp scripts/studio-probe/render-scene.rs "$SOLIDCRAFT/crates/gpu/examples/scadence_studio_probe.rs"
for finish in plain printed; do
    unset SOLIDCRAFT_STUDIO_PRINT_PROBE
    if [ "$finish" = printed ]; then export SOLIDCRAFT_STUDIO_PRINT_PROBE=1; fi
    cargo run --manifest-path "$SOLIDCRAFT/Cargo.toml" --locked --release \
        -p solidcraft-gpu --example scadence_studio_probe -- "$scratch/scene.json" "$scratch"
done
unset SOLIDCRAFT_STUDIO_PRINT_PROBE
```

The snapshot comes from SolidCraft's native in-memory `ProductScene`; JSON preserves its body meshes and smooth normals without exporting to STL. The harness produces opaque and explicitly transmissive variants at 480 × 270 and 1920 × 1080, each with a matching unlayered control. On Apple silicon (Metal), all eight renders passed the renderer's optical validation. Close crops show visible lines on the opaque cylinder and in highlights and refracted edges on the translucent cylinder. The yellow rear body remains visible through the tinted material. Output backgrounds are opaque.

The patch perturbs shading normals in both material branches without changing geometric normals or optical boundaries. It uses a 0.32 mm world-Z period with pixel-footprint filtering. In particular, it leaves `studio_weights.w` at zero: the path tracer uses that field to prevent contraction in precise optical calculations. `SOLIDCRAFT_STUDIO_PRINT_PROBE` is a local comparison switch only; a shipped Studio needs an explicit per-job option. Subsurface scattering, photon modes, denoising, and the desktop dialog were not tested.

`render-fixture.sh` is an alternative if you already have the full patched `solidcraft-cli`. It uses Scadence's native `.sc` export in place of the mesh snapshot.
