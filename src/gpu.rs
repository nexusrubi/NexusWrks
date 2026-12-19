//! Viewport shading on the GPU. Each object's triangles are built once (world
//! positions, normals, colour, material numbers) and kept until the object
//! changes; lighting (Solid's studio light, Material Preview's scene lights,
//! effect lights) runs in a fragment shader. Before this the CPU lit every
//! vertex of every object each frame, which made big scenes lag on phones.

use crate::app::{App, RenderView, Shading};
use crate::mesh::EvalMesh;
use crate::scene::{Kind, Object};
use macroquad::material::{gl_use_default_material, gl_use_material, load_material, Material, MaterialParams};
use macroquad::miniquad::*;
use macroquad::models::Vertex;
use macroquad::prelude::*;
use std::rc::Rc;

const MAX_LIGHTS: usize = 8;

const VS: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;
varying mediump vec2 uv;
varying lowp vec4 color;
varying highp vec3 wpos;
varying mediump vec3 wnrm;
varying mediump float mat;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    vec4 w = Model * vec4(position, 1.0);
    gl_Position = Projection * w;
    wpos = w.xyz;
    wnrm = normal.xyz;
    mat = normal.w;
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const FS: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 uv;
varying vec4 color;
varying vec3 wpos;
varying vec3 wnrm;
varying float mat;
uniform sampler2D Texture;
uniform vec3 CamPos;
uniform vec3 CamDir;
uniform vec3 CamUp;
uniform vec3 CamRight;
uniform vec4 Params; // x: ortho, y: mode (0 solid, 1 material), z: light count, w: effect light count
uniform vec4 World;  // rgb, strength
uniform vec4 LPos[8];
uniform vec4 LCol[8];
uniform vec4 FPos[8];
uniform vec4 FCol[8];

float tone(float x) { return min(x / (1.0 + x * 0.35), 1.0); }

void main() {
    vec4 tex = texture2D(Texture, uv);
    vec3 b = tex.rgb * color.rgb;
    vec3 v = Params.x > 0.5 ? -CamDir : normalize(CamPos - wpos);
    vec3 n = normalize(wnrm);
    if (dot(n, v) < 0.0) n = -n;
    // Three numbers 0-7 packed as m*64 + r*8 + e (exact even at mediump precision).
    float pk = floor(mat + 0.5);
    float metallic = floor(pk / 64.0 + 0.001) / 7.0;
    float rough = floor(mod(pk, 64.0) / 8.0 + 0.001) / 7.0;
    float emit = mod(pk, 8.0) / 7.0;
    vec3 c;
    if (Params.y < 0.5) {
        vec3 l1 = normalize(v + CamUp * 0.8 - CamRight * 0.5);
        vec3 l2 = normalize(CamRight + CamUp * 0.2);
        float i = 0.30 + 0.62 * max(dot(n, l1), 0.0) + 0.15 * max(dot(n, l2), 0.0);
        c = min(b * i, vec3(1.0));
    } else {
        float amb = 0.2 + 0.25 * World.w;
        vec3 diff = vec3(0.0);
        vec3 spec = vec3(0.0);
        float shin = 4.0 + (1.0 - rough) * (1.0 - rough) * 120.0;
        for (int k = 0; k < 8; k++) {
            if (float(k) >= Params.z) break;
            vec3 ld = LPos[k].xyz - wpos;
            float d2 = max(dot(ld, ld), 0.5);
            vec3 l = normalize(ld);
            vec3 lc = LCol[k].rgb * LCol[k].w * min(30.0 / d2, 2.5);
            diff += lc * max(dot(n, l), 0.0);
            vec3 h = normalize(l + v);
            spec += lc * pow(max(dot(n, h), 0.0), shin) * (1.0 - rough * 0.8);
        }
        if (Params.z < 0.5) {
            diff += vec3(max(dot(n, normalize(v + CamUp)), 0.0));
        }
        vec3 sky = (World.rgb * 0.6 + vec3(0.25)) * (0.5 + 0.5 * n.z) * amb * 1.6;
        float kd = 1.0 - metallic * 0.85;
        vec3 sc = mix(vec3(1.0), b, metallic);
        vec3 x = b * (diff * kd + sky + vec3(amb * 0.55)) + spec * sc;
        c = vec3(tone(x.r), tone(x.g), tone(x.b));
        c = min(c + b * emit, vec3(1.0));
    }
    // Light from effects (fire, explosions...).
    vec3 fx = vec3(0.0);
    for (int k = 0; k < 8; k++) {
        if (float(k) >= Params.w) break;
        vec3 d = FPos[k].xyz - wpos;
        float d2 = max(dot(d, d), 0.04);
        float ndl = max(dot(n, d) / sqrt(d2), 0.0) * 0.8 + 0.2;
        fx += FCol[k].rgb * FCol[k].w * ndl / (1.0 + d2 * 1.5);
    }
    c = min(c + b * fx, vec3(1.0));
    gl_FragColor = vec4(c, 1.0);
}"#;

pub fn scene_material() -> Option<Material> {
    load_material(
        ShaderSource::Glsl { vertex: VS, fragment: FS },
        MaterialParams {
            pipeline_params: PipelineParams {
                depth_test: Comparison::LessOrEqual,
                depth_write: true,
                color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
                ..Default::default()
            },
            uniforms: vec![
                UniformDesc::new("CamPos", UniformType::Float3),
                UniformDesc::new("CamDir", UniformType::Float3),
                UniformDesc::new("CamUp", UniformType::Float3),
                UniformDesc::new("CamRight", UniformType::Float3),
                UniformDesc::new("Params", UniformType::Float4),
                UniformDesc::new("World", UniformType::Float4),
                UniformDesc::new("LPos", UniformType::Float4).array(MAX_LIGHTS),
                UniformDesc::new("LCol", UniformType::Float4).array(MAX_LIGHTS),
                UniformDesc::new("FPos", UniformType::Float4).array(MAX_LIGHTS),
                UniformDesc::new("FCol", UniformType::Float4).array(MAX_LIGHTS),
            ],
            textures: vec![],
        },
    )
    .map_err(|e| eprintln!("scene shader: {e:?} (using CPU shading)"))
    .ok()
}

/// One object's triangles, ready to draw, in chunks that fit macroquad's buffers.
pub struct GpuMesh {
    key: u64,
    pub chunks: Vec<(Vec<Vertex>, Vec<u16>)>,
    pub used: u64,
}

const CHUNK: usize = 2400;

fn pack_material(o: &Object, mode: Shading) -> f32 {
    let q = |x: f32| (x.clamp(0.0, 1.0) * 7.0).round();
    let e = if mode == Shading::Material { (o.emission * 0.6).min(1.0) } else { 0.0 };
    q(o.metallic) * 64.0 + q(o.roughness) * 8.0 + q(e)
}

impl App {
    /// Sets the shader's camera and light uniforms for this view (call once per scene draw).
    pub fn gpu_begin(&self, rv: &RenderView, mode: Shading) -> bool {
        let Some(mat) = &self.scene_mat else { return false };
        mat.set_uniform("CamPos", rv.eye);
        mat.set_uniform("CamDir", rv.fwd);
        mat.set_uniform("CamUp", rv.up);
        mat.set_uniform("CamRight", rv.right);
        let mut lp = [Vec4::ZERO; MAX_LIGHTS];
        let mut lc = [Vec4::ZERO; MAX_LIGHTS];
        let mut n = 0;
        for o in self.scene.objects.iter().filter(|o| o.kind == Kind::Light && o.visible).take(MAX_LIGHTS) {
            lp[n] = o.pos.extend(1.0);
            lc[n] = vec4(o.color.r, o.color.g, o.color.b, o.energy / 1000.0);
            n += 1;
        }
        let mut fp = [Vec4::ZERO; MAX_LIGHTS];
        let mut fc = [Vec4::ZERO; MAX_LIGHTS];
        let mut f = 0;
        for l in self.fx.lights.iter().take(MAX_LIGHTS) {
            fp[f] = l.pos.extend(1.0);
            fc[f] = vec4(l.col.r, l.col.g, l.col.b, l.power * (l.life / l.max).clamp(0.0, 1.0));
            f += 1;
        }
        let ortho = if rv.ortho { 1.0 } else { 0.0 };
        mat.set_uniform("Params", vec4(ortho, if mode == Shading::Material { 1.0 } else { 0.0 }, n as f32, f as f32));
        mat.set_uniform("World", vec4(self.world_color.r, self.world_color.g, self.world_color.b, self.world_strength));
        mat.set_uniform_array("LPos", &lp[..]);
        mat.set_uniform_array("LCol", &lc[..]);
        mat.set_uniform_array("FPos", &fp[..]);
        mat.set_uniform_array("FCol", &fc[..]);
        true
    }

    /// Draws an object's surface with the scene shader. False: no shader (use the CPU path).
    pub fn gpu_draw(&self, o: &Object, em: &Rc<EvalMesh>, m: Mat4, mode: Shading, tex: Option<&(Texture2D, &[[f32; 2]])>, cacheable: bool) -> bool {
        let Some(mat) = &self.scene_mat else { return false };
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (Rc::as_ptr(em) as usize).hash(&mut h);
        o.rev.hash(&mut h);
        for v in m.to_cols_array() {
            v.to_bits().hash(&mut h);
        }
        for v in [o.color.r, o.color.g, o.color.b, pack_material(o, mode)] {
            v.to_bits().hash(&mut h);
        }
        o.smooth.hash(&mut h);
        tex.is_some().hash(&mut h);
        let key = h.finish();
        let frame = self.frame_no;
        let mut cache = self.gpu_cache.borrow_mut();
        let entry = cache.entry(o.uid).or_insert_with(|| GpuMesh { key: key.wrapping_add(1), chunks: Vec::new(), used: frame });
        entry.used = frame;
        if entry.key != key || !cacheable {
            entry.key = key;
            let t = std::time::Instant::now();
            entry.chunks = build(o, em, m, mode, tex.map(|t| t.1));
            crate::app::perf_log("gpu_build", t.elapsed().as_secs_f64());
        }
        gl_use_material(mat);
        let gl = unsafe { get_internal_gl() }.quad_gl;
        gl.texture(tex.map(|t| &t.0));
        gl.draw_mode(DrawMode::Triangles);
        for (v, i) in &entry.chunks {
            gl.geometry(v, i);
        }
        gl.texture(None);
        gl_use_default_material();
        true
    }

    /// Forgets meshes of objects not drawn for a while.
    pub fn gpu_gc(&self) {
        let now = self.frame_no;
        if now % 120 == 0 {
            self.gpu_cache.borrow_mut().retain(|_, g| now.saturating_sub(g.used) < 600);
            // Pictures of deleted objects: free their GPU textures.
            let mut tc = self.tex_cache.borrow_mut();
            if !tc.is_empty() {
                let live: std::collections::HashSet<u64> = self.scene.objects.iter().filter(|o| o.texture.is_some()).map(|o| o.uid).collect();
                tc.retain(|k, _| live.contains(k));
            }
        }
    }
}

fn build(o: &Object, em: &EvalMesh, m: Mat4, mode: Shading, uv: Option<&[[f32; 2]]>) -> Vec<(Vec<Vertex>, Vec<u16>)> {
    let wp: Vec<Vec3> = em.pos.iter().map(|p| m.transform_point3(*p)).collect();
    let nm = Mat3::from_mat4(m.inverse().transpose());
    let wn: Vec<Vec3> = if o.smooth { em.vnormals.iter().map(|n| (nm * *n).normalize_or_zero()).collect() } else { Vec::new() };
    let base = if uv.is_some() { WHITE } else { o.color };
    let col = [(base.r * 255.0) as u8, (base.g * 255.0) as u8, (base.b * 255.0) as u8, 255];
    let packed = pack_material(o, mode);
    let mut chunks = Vec::new();
    let mut verts: Vec<Vertex> = Vec::with_capacity(CHUNK.min(em.tris.len() * 3));
    let mut idx: Vec<u16> = Vec::with_capacity(verts.capacity());
    for (ti, t) in em.tris.iter().enumerate() {
        if verts.len() + 3 > CHUNK {
            chunks.push((std::mem::take(&mut verts), std::mem::take(&mut idx)));
        }
        let p = [wp[t[0] as usize], wp[t[1] as usize], wp[t[2] as usize]];
        let fnrm = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let base_i = verts.len() as u16;
        for k in 0..3 {
            let n = if o.smooth { wn[t[k] as usize] } else { fnrm };
            let tuv = match uv {
                Some(uv) => Vec2::from_array(uv[em.tri_corners[ti][k] as usize]),
                None => Vec2::ZERO,
            };
            verts.push(Vertex { position: p[k], uv: tuv, color: col, normal: n.extend(packed) });
        }
        idx.extend_from_slice(&[base_i, base_i + 1, base_i + 2]);
    }
    if !verts.is_empty() {
        chunks.push((verts, idx));
    }
    chunks
}
