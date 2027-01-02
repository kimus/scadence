struct Camera {
    orbit_zoom: vec4<f32>,
    origin_step: vec4<f32>,
    fit_extent: vec4<f32>,
    pan: vec4<f32>,
    grid_offset: vec4<f32>,
    grid_u: vec4<f32>,
    grid_v: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var solid_depth: texture_depth_2d;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) @interpolate(flat) accented: u32,
}

fn orbit(v: vec3<f32>) -> vec3<f32> {
    let yaw = camera.orbit_zoom.x;
    let pitch = camera.orbit_zoom.y;
    let x = cos(yaw) * v.x - sin(yaw) * v.y;
    let y = sin(yaw) * v.x + cos(yaw) * v.y;
    return vec3(x, cos(pitch) * v.z - sin(pitch) * y,
        cos(pitch) * y + sin(pitch) * v.z);
}

const NEAR_W: f32 = 0.02;

fn project(p: vec3<f32>) -> vec4<f32> {
    let v = orbit(p - camera.pan.xyz);
    let k = camera.pan.w;
    let w = 1.0 + k * v.z;
    // Infinite far plane for perspective; keep the orthographic depth range unchanged.
    let z = select(0.5 + camera.fit_extent.w * v.z, w - NEAR_W, k > 0.0);
    return vec4(v.xy * camera.orbit_zoom.z * camera.fit_extent.xy, z, w);
}

@vertex fn vs(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @builtin(instance_index) material: u32) -> Vertex {
    return Vertex(project(position), orbit(normal), material);
}

@fragment fn fs(v: Vertex) -> @location(0) vec4<f32> {
    let studio = (v.accented & 0x1000000u) != 0u;
    let sun = normalize(select(vec3(-0.4, 0.65, -0.65), camera.origin_step.xyz, studio));
    let normal = v.normal / max(length(v.normal), 0.0001);
    let shade = 0.35 + 0.65 * max(0.0, dot(normal, sun));
    if studio {
        let rgb = vec3<f32>(vec3<u32>(v.accented >> 16u, v.accented >> 8u, v.accented) & vec3<u32>(255u)) / 255.0;
        let selected = (v.accented & 0x2000000u) != 0u;
        let lit = min(vec3(1.0), shade * camera.origin_step.w * rgb);
        return vec4(select(lit, mix(lit, vec3(0.19, 0.70, 0.90) * shade, 0.45), selected), 1.0);
    }
    let base = select(vec3(0.64, 0.68, 0.72), vec3(0.19, 0.70, 0.90), v.accented != 0u);
    return vec4(shade * base, 1.0);
}

@fragment fn fs_ghost(v: Vertex) -> @location(0) vec4<f32> {
    let shade = 0.7 + 0.3 * abs(normalize(v.normal).z);
    let alpha = 0.27;
    return vec4(vec3(0.18, 0.72, 0.95) * shade * alpha, alpha);
}

struct SketchFill {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) level: u32,
}

@vertex fn vs_sketch(@location(0) position: vec3<f32>, @builtin(instance_index) level: u32) -> SketchFill {
    return SketchFill(project(position), level);
}

@fragment fn fs_sketch(v: SketchFill) -> @location(0) vec4<f32> {
    let alpha = array<f32, 3>(0.19, 0.28, 0.36)[v.level];
    let base = select(vec3(0.07, 0.15, 0.58), vec3(0.92, 0.43, 0.025), v.level != 0u);
    return vec4(base * alpha, alpha);
}

struct EdgeStroke {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) extent: f32,
    @location(2) @interpolate(flat) radius: f32,
    @location(3) @interpolate(flat) a: vec3<f32>,
    @location(4) @interpolate(flat) b: vec3<f32>,
    @location(5) @interpolate(flat) slope_a: vec3<f32>,
    @location(6) @interpolate(flat) slope_b: vec3<f32>,
}

fn depth_slope(normal: vec3<f32>, at: vec3<f32>) -> vec3<f32> {
    let n = orbit(normal);
    let k = camera.pan.w;
    // Projected depth is affine on a plane, even under perspective.
    let denominator = n.z + k * dot(n, orbit(at - camera.pan.xyz));
    if abs(denominator) < 0.02 { return vec3(0.0); }
    let factor = select(camera.fit_extent.w, NEAR_W * k, k > 0.0);
    let slope = -n.xy * factor / (denominator * camera.orbit_zoom.z * camera.fit_extent.xy);
    return vec3(slope, 1.0);
}

// Draw an antialiased capsule so adjacent segments meet even at acute corners.
fn edge_point(a: vec3<f32>, b: vec3<f32>, n: vec3<f32>, m: vec3<f32>, i: u32, radius: f32) -> EdgeStroke {
    var ca = project(a);
    var cb = project(b);
    if ca.w < NEAR_W && cb.w < NEAR_W {
        return EdgeStroke(vec4(2.0, 2.0, 0.0, 1.0), vec2(0.0), 0.0, radius,
            vec3(0.0), vec3(0.0), vec3(0.0), vec3(0.0));
    }
    if ca.w < NEAR_W { ca = mix(ca, cb, (NEAR_W - ca.w) / (cb.w - ca.w)); }
    if cb.w < NEAR_W { cb = mix(cb, ca, (NEAR_W - cb.w) / (ca.w - cb.w)); }
    let pa = vec4(ca.xyz / ca.w, 1.0);
    let pb = vec4(cb.xyz / cb.w, 1.0);
    let point_scale = camera.fit_extent.xy * camera.orbit_zoom.w;
    let delta = (pb.xy - pa.xy) / point_scale;
    let extent = length(delta);
    let forward = select(vec2(1.0, 0.0), delta / max(extent, 0.000001), extent > 0.000001);
    let across = vec2(-forward.y, forward.x);
    let end = array<u32, 6>(0u, 1u, 1u, 0u, 1u, 0u)[i] != 0u;
    let side = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0)[i];
    let p = select(pa, pb, end);
    let pad = radius + 1.0;
    let local = vec2(select(-pad, extent + pad, end), pad * side);
    let offset = (forward * select(-pad, pad, end) + across * local.y) * point_scale;
    return EdgeStroke(vec4(p.xy + offset, p.zw), local, extent, radius,
        pa.xyz, pb.xyz, depth_slope(n, a), depth_slope(m, a));
}

@vertex fn vs_edge(@location(0) a: vec3<f32>, @location(1) b: vec3<f32>,
    @location(2) n: vec3<f32>, @location(3) m: vec3<f32>, @builtin(vertex_index) i: u32) -> EdgeStroke {
    return edge_point(a, b, n, m, i, 0.8);
}

@vertex fn vs_edge_accent(@location(0) a: vec3<f32>, @location(1) b: vec3<f32>,
    @location(2) n: vec3<f32>, @location(3) m: vec3<f32>, @builtin(vertex_index) i: u32) -> EdgeStroke {
    return edge_point(a, b, n, m, i, 1.1);
}

fn edge_visible(v: EdgeStroke) -> bool {
    // Test the centerline rather than the widened stroke. A nearby sample on
    // either adjoining plane is evidence of visibility, even at grazing angles.
    let t = clamp(v.local.x / max(v.extent, 0.000001), 0.0, 1.0);
    let p = mix(v.a, v.b, t);
    let size = vec2<f32>(textureDimensions(solid_depth));
    let center = (p.xy * vec2(0.5, -0.5) + 0.5) * size;
    let base = vec2<i32>(floor(center - 0.5));
    let depth_per_unit = select(camera.fit_extent.w, camera.pan.w * (1.0 - p.z) * (1.0 - p.z) / NEAR_W, camera.pan.w > 0.0);
    let epsilon = max(0.000003, 0.1 * depth_per_unit * camera.orbit_zoom.w / camera.orbit_zoom.z);
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let texel = clamp(base + vec2(x,y), vec2(0), vec2<i32>(size) - 1);
            let depth = textureLoad(solid_depth, texel, 0);
            let delta = (vec2<f32>(texel) + 0.5 - center) / size * vec2(2.0, -2.0);
            if depth >= p.z - epsilon ||
                (v.slope_a.z > 0.0 && abs(depth - p.z - dot(delta, v.slope_a.xy)) <= epsilon) ||
                (v.slope_b.z > 0.0 && abs(depth - p.z - dot(delta, v.slope_b.xy)) <= epsilon) {
                return true;
            }
        }
    }
    return false;
}

fn stroke(v: EdgeStroke, ink: vec3<f32>) -> vec4<f32> {
    let d = length(vec2(v.local.x - clamp(v.local.x, 0.0, v.extent), v.local.y));
    let alpha = clamp(0.5 + (v.radius - d) / max(fwidth(d), 0.35), 0.0, 1.0);
    if alpha == 0.0 || !edge_visible(v) { discard; }
    return vec4(ink * alpha, alpha);
}

@fragment fn fs_edge(v: EdgeStroke) -> @location(0) vec4<f32> {
    return stroke(v, vec3(0.035, 0.05, 0.065));
}

@fragment fn fs_edge_accent(v: EdgeStroke) -> @location(0) vec4<f32> {
    return stroke(v, vec3(0.24, 0.80, 1.0));
}

struct Guide {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) grid: u32,
}

@vertex fn vs_guides(@builtin(vertex_index) i: u32) -> Guide {
    let origin = camera.origin_step.xyz;
    let subdivisions = 5u;
    let half_grid = select(16u, 32u, camera.pan.w > 0.0) * subdivisions;
    let lines = 2u * half_grid + 1u;
    let grid_vertices = 4u * lines;
    if i < grid_vertices {
        let grid_origin = origin + camera.grid_offset.xyz;
        let step = camera.origin_step.w;
        let coarse = step * f32(subdivisions);
        let from_grid = camera.pan.xyz - grid_origin;
        let local = vec2(dot(from_grid, camera.grid_u.xyz), dot(from_grid, camera.grid_v.xyz));
        let base = round(local / coarse) * f32(subdivisions);
        let line = i / 2u;
        let half = f32(half_grid);
        let offset = f32(line % lines) - half;
        let end = select(-half, half, i % 2u == 1u);
        let across = line < lines;
        let delta = select(vec2(end, offset), vec2(offset, end), across);
        let index = select(base.y, base.x, across) + offset;
        let major = abs(index - f32(subdivisions) * round(index / f32(subdivisions))) < 0.1;
        let alpha = select(0.38, 0.72, major);
        let ink = vec3(0.20);
        let uv = (base + delta) * step;
        let world = grid_origin + uv.x * camera.grid_u.xyz + uv.y * camera.grid_v.xyz;
        return Guide(project(world), vec4(ink * alpha, alpha), select(1u, 2u, major));
    }
    let axes = array(vec3(1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, 1.0));
    let colors = array(vec3(0.95, 0.26, 0.24), vec3(0.32, 0.81, 0.36), vec3(0.36, 0.59, 1.0));
    let j = i - grid_vertices;
    let axis = j / 2u;
    let alpha = 0.9;
    let p = origin + axes[axis] * f32(j % 2u) * camera.fit_extent.z;
    return Guide(project(p), vec4(colors[axis] * alpha, alpha), 0u);
}

@fragment fn fs_guides(v: Guide) -> @location(0) vec4<f32> {
    // At 0° the projection's w is always 1; keep the orthographic grid crisp.
    let fade_start = select(1.05, 1.15, v.grid == 2u);
    let fade_end = select(1.95, 2.45, v.grid == 2u);
    let fade = 1.0 - smoothstep(fade_start, fade_end, 1.0 / v.position.w);
    return v.color * select(1.0, fade, v.grid != 0u);
}
