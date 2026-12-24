// Anvil3D downlevel-safe WGSL shaders (compatible with OpenGL 4.0 / GLES 3.0 / Intel HD 4000).
// No compute shaders, no storage buffers, no texture arrays, no polygon-mode extensions required.

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,       // xyz = direction TOWARDS light
    sun_color: vec4<f32>,     // rgb = color, w = intensity
    ambient_sky: vec4<f32>,   // rgb = sky ambient, w = shade_mode (as f32 bits -> cast)
    ambient_ground: vec4<f32>,// rgb = ground ambient
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    base_color: vec4<f32>,
    params: vec4<f32>, // x = metallic, y = roughness, z = selected (0/1), w = shade_override (0 = use frame)
    emission: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;

@group(1) @binding(0)
var<uniform> obj: ObjectUniforms;

struct MeshVsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct MeshVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_mesh(in: MeshVsIn) -> MeshVsOut {
    let wp = obj.model * vec4<f32>(in.position, 1.0);
    let wn = (obj.normal_mat * vec4<f32>(in.normal, 0.0)).xyz;
    var out: MeshVsOut;
    out.clip_pos = frame.view_proj * wp;
    out.world_pos = wp.xyz;
    out.world_normal = normalize(wn);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * denom * denom, 0.0001);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) * 0.125;
    let gv = n_dot_v / (n_dot_v * (1.0 - k) + k + 0.0001);
    let gl = n_dot_l / (n_dot_l * (1.0 - k) + k + 0.0001);
    return gv * gl;
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn aces_approx(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_mesh(in: MeshVsOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let mode = i32(frame.ambient_sky.w + 0.5);
    let selected = obj.params.z;

    var n = normalize(in.world_normal);
    if (!is_front) {
        n = -n;
    }
    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    let l = normalize(frame.sun_dir.xyz);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 0.001);

    var albedo = obj.base_color.rgb * in.color.rgb;
    var out_rgb = albedo;

    if (mode == 0) {
        // Solid studio shading (Blender-style pleasant neutral readability)
        let hemi = 0.5 + 0.5 * n.z;
        let fill_dir = normalize(vec3<f32>(-0.5, 0.6, 0.4));
        let fill = max(dot(n, fill_dir), 0.0) * 0.25;
        let spec = pow(max(dot(n, normalize(l + v)), 0.0), 28.0) * 0.18;
        let light = 0.34 + hemi * 0.18 + n_dot_l * 0.62 + fill;
        out_rgb = albedo * light + vec3<f32>(spec);
    } else if (mode == 1) {
        // Rendered PBR (GGX direct sun + hemisphere IBL approximation + emission)
        let metallic = clamp(obj.params.x, 0.0, 1.0);
        let roughness = clamp(obj.params.y, 0.05, 1.0);
        let h = normalize(v + l);
        let n_dot_h = max(dot(n, h), 0.0);
        let h_dot_v = max(dot(h, v), 0.0);

        let f0 = mix(vec3<f32>(0.04), albedo, metallic);
        let ndf = distribution_ggx(n_dot_h, roughness);
        let geo = geometry_smith(n_dot_v, n_dot_l, roughness);
        let f = fresnel_schlick(h_dot_v, f0);

        let spec = (ndf * geo * f) / max(4.0 * n_dot_v * n_dot_l, 0.001);
        let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
        let radiance = frame.sun_color.rgb * frame.sun_color.w;
        let direct = (kd * albedo / 3.14159265 + spec) * radiance * n_dot_l;

        let hemi = 0.5 + 0.5 * n.z;
        let env_diff = mix(frame.ambient_ground.rgb, frame.ambient_sky.rgb, hemi);
        let env_spec_f = fresnel_schlick(n_dot_v, f0);
        let refl_dir = reflect(-v, n);
        let sky_refl = mix(frame.ambient_ground.rgb, frame.ambient_sky.rgb * 1.4, clamp(refl_dir.z * 0.5 + 0.5, 0.0, 1.0));
        let ambient = env_diff * albedo * (1.0 - metallic) + sky_refl * env_spec_f * (1.0 - roughness * 0.65);

        let hdr = direct + ambient + obj.emission.rgb;
        out_rgb = aces_approx(hdr);
    } else if (mode == 2) {
        // Clay / sculpt readability mode
        let clay = vec3<f32>(0.76, 0.42, 0.30);
        let hemi = 0.5 + 0.5 * n.z;
        let cavity = 0.32 + 0.68 * n_dot_l;
        let rim = pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 3.0) * 0.22;
        out_rgb = clay * (0.28 + hemi * 0.24 + cavity * 0.56) + vec3<f32>(rim);
    } else if (mode == 3) {
        // Face orientation diagnostic (blue front, red back)
        let shade = 0.45 + 0.55 * n_dot_l;
        if (is_front) {
            out_rgb = vec3<f32>(0.14, 0.46, 0.92) * shade;
        } else {
            out_rgb = vec3<f32>(0.92, 0.16, 0.14) * shade;
        }
    } else if (mode == 5) {
        // UV checkerboard diagnostic
        let cell = floor(in.uv * 8.0);
        let checker = (cell.x + cell.y) - 2.0 * floor((cell.x + cell.y) * 0.5);
        let base = mix(vec3<f32>(0.18, 0.19, 0.22), vec3<f32>(0.82, 0.84, 0.86), checker);
        let uv_tint = vec3<f32>(fract(in.uv.x) * 0.35, fract(in.uv.y) * 0.35, 0.2);
        out_rgb = (base * 0.78 + uv_tint * 0.22) * (0.55 + 0.45 * n_dot_l);
    }

    if (selected > 0.5) {
        // Subtle warm orange Fresnel rim on selected object
        let rim = pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 2.6);
        out_rgb = mix(out_rgb, vec3<f32>(1.0, 0.58, 0.16), rim * 0.38);
    }

    // Output linear RGB — surface format handles sRGB encoding when applicable.
    return vec4<f32>(out_rgb, obj.base_color.a);
}

// --- Colored lines shader (Grid, Axes, Wireframe overlay, Transform Gizmos) ---

struct LineVsIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(in: LineVsIn) -> LineVsOut {
    var out: LineVsOut;
    out.clip_pos = frame.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_line(in: LineVsOut) -> @location(0) vec4<f32> {
    return in.color;
}

// --- Object-space wireframe pass (reuses mesh vertex buffer + deduplicated edge indices) ---

@vertex
fn vs_mesh_wire(in: MeshVsIn) -> LineVsOut {
    let wp = obj.model * vec4<f32>(in.position, 1.0);
    var out: LineVsOut;
    out.clip_pos = frame.view_proj * wp;
    // Slight depth bias toward camera so selection wireframe stays crisp over solid faces.
    out.clip_pos.z = max(out.clip_pos.z - 0.0005 * out.clip_pos.w, 0.0);
    out.color = obj.base_color;
    return out;
}
