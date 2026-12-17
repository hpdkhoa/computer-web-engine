//! POC engine (Rust + wgpu: WebGPU, falls back to WebGL2).
//! Units are one painted picture each, bent by an auto rig: a mesh over the picture's alpha, weights to bones
//! found by a pose model (tools/prep.py). Battle: side view, camera push, slash ribbon, sparks, hit stop, shake,
//! flash. Map: painted map, party walks, fog of war from the walked trail, faint hex grid where the party sees.
//! Battle (route A, 2026-12-15): one whole still picture per unit; motion and light come from code: squash and
//! stretch, lean, dash, rim light, hit flash, dissolve, glow, aura, ground ring, frame clips (VFX sheets), bitmap
//! numbers, hit stop, shake, shockwave, chroma, bloom on the effect layer. Timings follow the measured clip table.
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

mod juice;
use juice::*;

#[derive(Deserialize)] struct Bone { name: String, parent: Option<String>, head: [f32; 2] }
#[derive(Deserialize)] struct Rig { w: f32, h: f32, feet: [f32; 2], bones: Vec<Bone>, verts: Vec<[f32; 2]>, tris: Vec<u32>, bi: Vec<[usize; 3]>, bw: Vec<[f32; 3]>,
    #[serde(default)] uv: Vec<[f32; 2]>, #[serde(default)] tip_bone: Option<String>, #[serde(default)] tip: Option<[f32; 2]>, #[serde(default)] layers: Vec<Layer> }
#[derive(Deserialize)] struct Layer { name: String, t0: usize, t1: usize }
#[derive(Deserialize, Clone)] struct Anim { len: f32, #[serde(default)] hit: f32, #[serde(default)] trail: [f32; 2], keys: Vec<(f32, HashMap<String, f32>)> }
#[derive(Deserialize)] struct Show { battle: BattleDef, map: MapDef }
#[derive(Deserialize)] struct BattleDef { cycle: f32, a_attack: f32, b_attack: f32, a: [f32; 2], b: [f32; 2], scale: f32, dmg: [i32; 2] }
#[derive(Deserialize)] struct MapDef { path: Vec<[f32; 2]>, speed: f32, scale: f32, ghoul: [f32; 2], pois: Vec<[f32; 2]>, sight: f32, hex_r: f32 }

#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vtx { pos: [f32; 2], uv: [f32; 2], color: [f32; 4], add: [f32; 4], fx: [f32; 4], rim: [f32; 4] }
// fx: dissolve, rim probe offset u, v (uv units), blur mip level; rim: colour rgb, strength
#[repr(C)] #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals { view: [f32; 4], offset: [f32; 4], misc: [f32; 4], hexo: [f32; 4], grade: [f32; 4], shock: [f32; 4], post: [f32; 4], trail: [[f32; 4]; 32],
    cam: [[f32; 4]; 4], sp: [f32; 4] }   // space mode: camera centre, forward, right, up; fov, black hole scale, galaxy turn, on

#[derive(Clone, Copy)]
struct Aff { a: f32, b: f32, c: f32, d: f32, x: f32, y: f32 }
impl Aff {
    const ID: Aff = Aff { a: 1.0, b: 0.0, c: 0.0, d: 1.0, x: 0.0, y: 0.0 };
    fn mul(&self, o: &Aff) -> Aff { Aff { a: self.a * o.a + self.c * o.b, b: self.b * o.a + self.d * o.b, c: self.a * o.c + self.c * o.d,
        d: self.b * o.c + self.d * o.d, x: self.a * o.x + self.c * o.y + self.x, y: self.b * o.x + self.d * o.y + self.y } }
    fn ap(&self, p: [f32; 2]) -> [f32; 2] { [self.a * p[0] + self.c * p[1] + self.x, self.b * p[0] + self.d * p[1] + self.y] }
    /// rotate by deg about point (px, py), then move by (dx, dy)
    fn about(px: f32, py: f32, deg: f32, dx: f32, dy: f32) -> Aff {
        let (s, c) = deg.to_radians().sin_cos();
        Aff { a: c, b: s, c: -s, d: c, x: px - c * px + s * py + dx, y: py - s * px - c * py + dy }
    }
}

fn ease(u: f32) -> f32 { u * u * (3.0 - 2.0 * u) }
fn sample(a: &Anim, t: f32) -> HashMap<String, f32> {
    let k = &a.keys;
    if t <= k[0].0 { return k[0].1.clone(); }
    for i in 0..k.len() - 1 {
        let (t0, ref p0) = k[i]; let (t1, ref p1) = k[i + 1];
        if t <= t1 {
            let u = ease((t - t0) / (t1 - t0).max(1e-4));
            let mut o = HashMap::new();
            for (n, v) in p0 { o.insert(n.clone(), v + (p1.get(n).copied().unwrap_or(0.0) - v) * u); }
            for (n, w) in p1 { if !p0.contains_key(n) { o.insert(n.clone(), w * u); } }
            return o;
        }
    }
    k[k.len() - 1].1.clone()
}

struct Rng(u64);
impl Rng { fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 } }

struct Unit { rig: Rig, tex: usize, anims: HashMap<String, Anim>, tip: [f32; 2], tip_bone: usize, flash: f32, trail: Vec<[f32; 2]> }
struct Part { p: [f32; 2], v: [f32; 2], age: f32, life: f32, size: f32, c0: [f32; 4], c1: [f32; 4], add: bool, drag: f32, grav: f32 }
struct Draw { tex: usize, add: bool, i0: u32, n: u32, k: u8 }   // k: 0 picture, 1 space background, 2 planets, 3 stars

#[wasm_bindgen]
pub struct Engine {
    device: wgpu::Device, queue: wgpu::Queue, surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration,
    alpha_pipe: wgpu::RenderPipeline, add_pipe: wgpu::RenderPipeline, post_pipe: wgpu::RenderPipeline,
    space_pipe: wgpu::RenderPipeline, planet_pipe: wgpu::RenderPipeline, star_pipe: wgpu::RenderPipeline, space: Vec<f32>, bodies: Vec<f32>,
    bgl: wgpu::BindGroupLayout, sampler: wgpu::Sampler, globals: wgpu::Buffer,
    texs: Vec<(wgpu::BindGroup, [f32; 2])>, owned: HashMap<usize, wgpu::Texture>, post_bg: Option<wgpu::BindGroup>, scene_tex: Option<wgpu::TextureView>,
    vbuf: wgpu::Buffer, ibuf: wgpu::Buffer,
    show: Show, units: Vec<Unit>, parts: Vec<Part>, rng: Rng, backend: String,
    mode: u32, t: f32, bt: f32, mt: f32, last: f64, freeze: f32, stop: f32, shake: f32, flash: f32,
    events: Vec<String>, trail_pts: Vec<[f32; 2]>, party: [f32; 2], party_face: f32, walked: f32, met: bool, zoom: f32,
    hp: [i32; 2],
    post_bgl: wgpu::BindGroupLayout, glow_view: Option<wgpu::TextureView>, juice: Juice, fx: u32, tex_names: HashMap<String, usize>, scene: Vec<f32>,
}

const VIEW: [f32; 2] = [1280.0, 720.0];
const MAXV: usize = 20000;

impl Engine {
    fn resize(&mut self, w: u32, h: u32) {
        self.config.width = w; self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        let tex = self.device.create_texture(&wgpu::TextureDescriptor { label: Some("scene"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None });
        let tv = tex.create_view(&Default::default());
        // glow target: the additive layer (effects, glow copies) drawn again here; the post pass blooms it
        let gtex = self.device.create_texture(&wgpu::TextureDescriptor { label: Some("glow"), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None });
        let gv = gtex.create_view(&Default::default());
        self.post_bg = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.post_bgl, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tv) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&gv) }] }));
        self.scene_tex = Some(tv); self.glow_view = Some(gv);
    }

    /// pose of a unit: base animation at time ta plus an additive animation (hit) at time tb
    fn pose(&self, ui: usize, base: &str, ta: f32, extra: Option<(&str, f32)>) -> HashMap<String, f32> {
        let u = &self.units[ui];
        let mut p = sample(&u.anims[base], ta);
        if let Some((n, tb)) = extra { if let Some(a) = u.anims.get(n) { if tb >= 0.0 && tb < a.len {
            for (k, v) in sample(a, tb) { *p.entry(k).or_insert(0.0) += v; } } } }
        p
    }

    fn bone_world(&self, ui: usize, pose: &HashMap<String, f32>) -> Vec<Aff> {
        let rig = &self.units[ui].rig;
        let g = |k: &str| pose.get(k).copied().unwrap_or(0.0);
        let mut world: Vec<Aff> = Vec::with_capacity(rig.bones.len());
        let mut idx: HashMap<&str, usize> = HashMap::new();
        for (i, b) in rig.bones.iter().enumerate() {
            let local = if b.parent.is_none() { Aff::about(b.head[0], b.head[1], g(&b.name), g("dx"), g("dy")) }
                        else { Aff::about(b.head[0], b.head[1], g(&b.name), 0.0, 0.0) };
            let m = match &b.parent { None => local, Some(pn) => world[idx[pn.as_str()]].mul(&local) };
            world.push(m); idx.insert(&b.name, i);
        }
        world
    }

    /// emit a skinned unit; place: feet at (x, y), scale s (negative = mirror); returns the blade tip in view space
    fn emit_unit(&self, v: &mut Vec<Vtx>, ix: &mut Vec<u32>, ui: usize, pose: &HashMap<String, f32>, place: &Aff, color: [f32; 4], add: [f32; 4]) -> [f32; 2] {
        let u = &self.units[ui]; let rig = &u.rig;
        let bw = self.bone_world(ui, pose);
        let base = v.len() as u32;
        for (k, p) in rig.verts.iter().enumerate() {
            let (bi, w) = (rig.bi[k], rig.bw[k]);
            let mut q = [0.0f32; 2];
            for j in 0..3 { let r = bw[bi[j]].ap(*p); q[0] += r[0] * w[j]; q[1] += r[1] * w[j]; }
            let uv = if rig.uv.is_empty() { [p[0] / rig.w, p[1] / rig.h] } else { rig.uv[k] };
            v.push(Vtx { pos: place.ap(q), uv, color, add, fx: [0.0; 4], rim: [0.0; 4] });
        }
        if rig.layers.is_empty() { for t in &rig.tris { ix.push(base + t); } }
        else {
            // draw order by layer; z_weapon >= 0.5 puts the weapon behind the torso (overhead wind-up)
            let mut order: Vec<usize> = (0..rig.layers.len()).collect();
            if pose.get("z_weapon").copied().unwrap_or(0.0) >= 0.5 {
                if let (Some(w), Some(_)) = (rig.layers.iter().position(|l| l.name == "weapon"), rig.layers.iter().position(|l| l.name == "torso")) {
                    order.retain(|&i| i != w);
                    let tpos = order.iter().position(|&i| rig.layers[i].name == "torso").unwrap();
                    order.insert(tpos, w);
                }
            }
            for i in order { let l = &rig.layers[i]; for t in &rig.tris[l.t0..l.t1] { ix.push(base + t); } }
        }
        place.ap(bw[u.tip_bone].ap(u.tip))
    }

    fn quad(v: &mut Vec<Vtx>, ix: &mut Vec<u32>, c: [f32; 2], hw: f32, hh: f32, rot: f32, uv: [f32; 4], color: [f32; 4]) {
        let (s, co) = rot.sin_cos(); let b = v.len() as u32;
        for (dx, dy, u, w) in [(-hw, -hh, uv[0], uv[1]), (hw, -hh, uv[2], uv[1]), (hw, hh, uv[2], uv[3]), (-hw, hh, uv[0], uv[3])] {
            v.push(Vtx { pos: [c[0] + co * dx - s * dy, c[1] + s * dx + co * dy], uv: [u, w], color, add: [0.0; 4], fx: [0.0; 4], rim: [0.0; 4] });
        }
        ix.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    fn burst(&mut self, at: [f32; 2], dir: f32, ichor: bool) {
        for _ in 0..70 {
            let a = dir + (self.rng.f() * 2.0 - 1.0) * 1.0; let sp = 300.0 + self.rng.f() * 700.0;
            self.parts.push(Part { p: at, v: [a.cos() * sp, a.sin() * sp - 120.0], age: 0.0, life: 0.25 + self.rng.f() * 0.35, size: 3.0 + self.rng.f() * 5.0,
                c0: [1.0, 0.85, 0.45, 1.0], c1: [1.0, 0.35, 0.05, 0.0], add: true, drag: 2.5, grav: 900.0 });
        }
        for _ in 0..28 {
            let a = dir + (self.rng.f() * 2.0 - 1.0) * 0.7; let sp = 150.0 + self.rng.f() * 380.0;
            let c = if ichor { [0.16, 0.05, 0.08, 0.95] } else { [0.45, 0.04, 0.03, 0.95] };
            self.parts.push(Part { p: at, v: [a.cos() * sp, a.sin() * sp - 200.0], age: 0.0, life: 0.5 + self.rng.f() * 0.4, size: 4.0 + self.rng.f() * 6.0,
                c0: c, c1: [c[0], c[1], c[2], 0.0], add: false, drag: 1.0, grav: 1300.0 });
        }
        // the flash ring
        self.parts.push(Part { p: at, v: [0.0; 2], age: 0.0, life: 0.18, size: 90.0, c0: [1.0, 0.95, 0.8, 1.0], c1: [1.0, 0.6, 0.2, 0.0], add: true, drag: 0.0, grav: 0.0 });
    }

    fn dust(&mut self, at: [f32; 2], dir: f32) {
        for _ in 0..3 {
            let sp = 40.0 + self.rng.f() * 80.0;
            self.parts.push(Part { p: [at[0] + (self.rng.f() - 0.5) * 30.0, at[1] - self.rng.f() * 6.0], v: [-dir * sp, -20.0 - self.rng.f() * 40.0], age: 0.0,
                life: 0.6 + self.rng.f() * 0.4, size: 14.0 + self.rng.f() * 14.0, c0: [0.62, 0.55, 0.45, 0.35], c1: [0.62, 0.55, 0.45, 0.0], add: false, drag: 1.5, grav: -20.0 });
        }
    }

    fn step_parts(&mut self, dt: f32) {
        for p in self.parts.iter_mut() {
            p.age += dt; let k = (1.0 - p.drag * dt).max(0.0);
            p.v[0] *= k; p.v[1] = p.v[1] * k + p.grav * dt; p.p[0] += p.v[0] * dt; p.p[1] += p.v[1] * dt;
        }
        self.parts.retain(|p| p.age < p.life);
    }
}

#[wasm_bindgen]
impl Engine {
    pub fn backend(&self) -> String { self.backend.clone() }
    /// office scene: flat sprite list, 11 floats each: tex, cx, cy, half w, half h, rot, r, g, b, a, add (0/1); logical 1280 x 720
    pub fn set_sprites(&mut self, data: Vec<f32>) { self.scene = data; }
    /// space mode (mode 3, the Office galaxy feeling, the owner 2026-12-17: "upgrade our engine to have the same effect and
    /// feature to support at least this galaxy feeling"): the camera for the space pass, 16 floats: centre xyz, forward xyz,
    /// right xyz, up xyz, fov (tan of half the height), black hole scale, galaxy turn (rad), on (0 or 1)
    pub fn set_space(&mut self, data: Vec<f32>) { if self.texs.is_empty() { self.add_texture(1, 1, vec![0, 0, 0, 0]); } self.space = data; }
    /// space mode bodies, 16 floats each, drawn in the order given (far first), in canvas pixels: type (0 planet, 1 star),
    /// kind (planet 0..10, star 0 white, 1 pulsar, 2 nursery, 3 remnant, 4 binary, 5 white dwarf, 6 yellow), centre x, y,
    /// half size, Q (half size / radius, planets), light xyz (view space), glow, fade, seed, beam axis xyz (pulsar), -
    pub fn set_bodies(&mut self, data: Vec<f32>) { self.bodies = data; }
    pub fn time(&self) -> f32 { self.t }
    pub fn set_mode(&mut self, m: u32) { self.mode = m; self.bt = 0.0; self.parts.clear(); self.juice.clips.clear(); self.juice.nums.clear(); self.juice.queue.clear(); self.juice.act = None; self.juice.dim = 0.0;
        for a in self.juice.actors.iter_mut() { a.x = a.home[0]; a.hp = 100; a.atk = -1; a.dissolve = 0.0; a.charged = 0.0; a.lean = 0.0; a.stretch = 0.0; } for u in self.units.iter_mut() { u.trail.clear(); } self.hp = [100, 100]; }
    pub fn events(&mut self) -> String { let s = self.events.join(";"); self.events.clear(); s }
    /// asset loader: a texture with a name (the file name); returns its index
    pub fn add_texture_named(&mut self, name: String, w: u32, h: u32, data: Vec<u8>) -> usize {
        let i = self.add_texture(w, h, data); self.tex_names.insert(name, i); i
    }
    pub fn tex_id(&self, name: String) -> i32 { self.tex_names.get(&name).map(|i| *i as i32).unwrap_or(-1) }
    /// route A battle: stills from the manifest ({name: {w, h, feet, drawn_h, rim}})
    pub fn setup_battle(&mut self, stills_json: String) -> Result<(), JsValue> {
        let stills: HashMap<String, StillDef> = serde_json::from_str(&stills_json).map_err(js)?;
        self.setup_actors(stills).map_err(js)
    }
    /// bitmap font: atlas texture index + {"h": px, "glyphs": {"0": [u0, v0, u1, v1, advance px], ...}}
    pub fn add_font(&mut self, tex: usize, json: String) -> Result<(), JsValue> {
        #[derive(Deserialize)] struct F { h: f32, w: f32, glyphs: HashMap<String, [f32; 5]> }
        let f: F = serde_json::from_str(&json).map_err(js)?;
        let glyphs = f.glyphs.into_iter().filter_map(|(k, v)| k.chars().next().map(|c| (c, v))).collect();
        self.juice.font = Some(Font { tex, h: f.h, w: f.w, glyphs }); Ok(())
    }
    /// queue an action: kind attack | ult | death, who 0 survivor, 1 ghoul
    pub fn act(&mut self, kind: String, who: usize) {
        let k = match kind.as_str() { "ult" => Kind::Ult, "death" => Kind::Death, _ => Kind::Attack };
        self.queue_act(k, who.min(1));
    }
    pub fn set_auto(&mut self, on: bool) { self.juice.auto = on; self.juice.auto_t = 0.6; }
    pub fn set_fx(&mut self, name: String, on: bool) { if let Some(b) = fx_bit(&name) { if on { self.fx |= b } else { self.fx &= !b } } }
    pub fn fx_names(&self) -> String { FX_NAMES.join(",") }
    pub fn battle_ready(&self) -> bool { self.juice.ready }
    pub fn vertex_count(&self) -> u32 { (self.units.iter().map(|u| u.rig.verts.len()).sum::<usize>()) as u32 }

    /// add an RGBA texture (straight alpha); premultiplied and mip-mapped here
    pub fn add_texture(&mut self, w: u32, h: u32, mut data: Vec<u8>) -> usize {
        for px in data.chunks_exact_mut(4) { let a = px[3] as u32; for c in 0..3 { px[c] = ((px[c] as u32 * a + 127) / 255) as u8; } }
        let levels = 32 - w.max(h).leading_zeros();
        let tex = self.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: levels, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
        let (mut cw, mut ch, mut cur) = (w, h, data);
        for lv in 0..levels {
            self.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: lv, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &cur, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * cw), rows_per_image: Some(ch) },
                wgpu::Extent3d { width: cw, height: ch, depth_or_array_layers: 1 });
            if lv + 1 == levels { break; }
            let (nw, nh) = ((cw / 2).max(1), (ch / 2).max(1));
            let mut nx = vec![0u8; (nw * nh * 4) as usize];
            for y in 0..nh { for x in 0..nw { for c in 0..4 {
                let mut s = 0u32;
                for (ox, oy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (x * 2 + ox).min(cw - 1); let sy = (y * 2 + oy).min(ch - 1);
                    s += cur[((sy * cw + sx) * 4 + c) as usize] as u32;
                }
                nx[((y * nw + x) * 4 + c) as usize] = ((s + 2) / 4) as u8;
            } } }
            cur = nx; cw = nw; ch = nh;
        }
        let tv = tex.create_view(&Default::default());
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.bgl, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tv) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) }] });
        self.texs.push((bg, [w as f32, h as f32]));
        self.texs.len() - 1
    }

    /// change a texture in place (the town ground, redrawn on each turn, drag or zoom): the old one is dropped, the index
    /// stays; one mip level, so a frequent upload costs only the copy (the owner, 2026-12-16: "B. Our engine, add texture
    /// update to it")
    pub fn update_texture(&mut self, id: usize, w: u32, h: u32, mut data: Vec<u8>) {
        if id >= self.texs.len() || w == 0 || h == 0 { return; }
        for px in data.chunks_exact_mut(4) { let a = px[3] as u32; for c in 0..3 { px[c] = ((px[c] as u32 * a + 127) / 255) as u8; } }
        let tex = self.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
        self.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
        let tv = tex.create_view(&Default::default());
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.bgl, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tv) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) }] });
        self.texs[id] = (bg, [w as f32, h as f32]);
        // the old copy goes at once: its GPU memory must not wait for a garbage collection
        if let Some(old) = self.owned.insert(id, tex) { old.destroy(); }
    }
    /// free a texture's GPU memory; its index stays and draws nothing (a 1 x 1 clear texel)
    pub fn free_texture(&mut self, id: usize) { self.update_texture(id, 1, 1, vec![0, 0, 0, 0]); }

    pub fn frame(&mut self, now_ms: f64, w: u32, h: u32) {
        let w = w.max(1); let h = h.max(1);
        if w != self.config.width || h != self.config.height || self.scene_tex.is_none() { self.resize(w, h); }
        let mut dt = if self.last == 0.0 { 0.0 } else { ((now_ms - self.last) / 1000.0) as f32 };
        self.last = now_ms; dt = dt.min(0.05);
        if self.freeze >= 0.0 { dt = if self.t < self.freeze { (self.freeze - self.t).min(1.0 / 60.0) } else { 0.0 }; }
        self.t += dt;
        // hit stop: the world pauses, the camera shake and flash keep going
        let wdt = if self.stop > 0.0 { self.stop -= dt; 0.0 } else { dt };
        self.shake = (self.shake - dt * 3.5).max(0.0); self.flash = (self.flash - dt * 5.0).max(0.0);
        for u in self.units.iter_mut() { u.flash = (u.flash - dt * 4.0).max(0.0); }
        self.step_parts(wdt);

        let mut v: Vec<Vtx> = Vec::with_capacity(4096); let mut ix: Vec<u32> = Vec::with_capacity(12000);
        let mut draws: Vec<Draw> = vec![];
        let cut = |draws: &mut Vec<Draw>, ix: &Vec<u32>, tex: usize, add: bool| {
            let n = ix.len() as u32; let i0 = draws.last().map(|d| d.i0 + d.n).unwrap_or(0);
            if n > i0 { draws.push(Draw { tex, add, i0, n: n - i0, k: 0 }); }
        };
        let full = [0.0, 0.0, 1.0, 1.0];
        let glow = [0.5, 0.5, 0.5, 0.5];   // centre texel of the spark: a solid glow for ribbons
        let mut trail_u: Vec<[f32; 4]> = vec![];

        if self.mode == 3 {
            // space: the background pass, then the bodies as shaded quads (same vertex layout, their own shaders)
            if self.space.len() >= 16 && self.space[15] > 0.5 { let i0 = ix.len() as u32; draws.push(Draw { tex: 0, add: false, i0, n: 0, k: 1 }); }
            let bd = std::mem::take(&mut self.bodies);
            let mut cur: Option<u8> = None; let mut start = ix.len() as u32;
            for b in bd.chunks_exact(16) {
                let k = if b[0] > 0.5 { 3u8 } else { 2u8 };
                if cur != Some(k) { if let Some(c) = cur { let n = ix.len() as u32; if n > start { draws.push(Draw { tex: 0, add: false, i0: start, n: n - start, k: c }); } } cur = Some(k); start = ix.len() as u32; }
                let (cx, cy, h) = (b[2], b[3], b[4]); let base = v.len() as u32;
                for (dx, dy, u, w) in [(-h, -h, -1.0, 1.0), (h, -h, 1.0, 1.0), (h, h, 1.0, -1.0), (-h, h, -1.0, -1.0)] {
                    v.push(Vtx { pos: [cx + dx, cy + dy], uv: [u, w], color: [b[6], b[7], b[8], b[9]], add: [b[1], b[11], b[10], b[5]], fx: [b[12], b[13], b[14], b[0]], rim: [0.0; 4] });
                }
                ix.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            if let Some(c) = cur { let n = ix.len() as u32; if n > start { draws.push(Draw { tex: 0, add: false, i0: start, n: n - start, k: c }); } }
            self.bodies = bd;
        } else if self.mode == 2 {
            let sc = std::mem::take(&mut self.scene);
            let mut cur: Option<(usize, bool)> = None;
            for s in sc.chunks_exact(11) {
                let key = (s[0] as usize, s[10] > 0.5);
                if let Some(k) = cur { if k != key { cut(&mut draws, &ix, k.0, k.1); } }
                cur = Some(key);
                let a = s[9]; let c = if key.1 { [s[6] * a, s[7] * a, s[8] * a, 0.0] } else { [s[6], s[7], s[8], a] };
                Engine::quad(&mut v, &mut ix, [s[1], s[2]], s[3], s[4], s[5], full, c);
            }
            if let Some(k) = cur { cut(&mut draws, &ix, k.0, k.1); }
            self.scene = sc;
        } else if self.mode == 0 && self.juice.ready {
            self.battle_a(dt, wdt, &mut v, &mut ix, &mut draws);
        } else if self.mode == 0 {
            // ---------- battle (old: bone rig) ----------
            let (cyc, aa, ba, sc, pa, pb, dmg) = { let b = &self.show.battle; (b.cycle, b.a_attack, b.b_attack, b.scale, b.a, b.b, b.dmg) };
            let prev = self.bt; self.bt = (self.bt + wdt) % cyc; let bt = self.bt;
            let a_atk = self.units[0].anims["attack"].clone(); let b_atk = self.units[1].anims["attack"].clone();
            let a_hit_t = aa + a_atk.hit; let b_hit_t = ba + b_atk.hit;
            let crossed = |x: f32| prev < x && bt >= x || (bt < prev && (x > prev || x <= bt));
            if crossed(a_hit_t) {
                self.stop = 0.09; self.shake = 1.0; self.flash = 0.35; self.units[1].flash = 1.0;
                let at = [pb[0] - 40.0, pb[1] - 0.62 * self.units[1].rig.h * sc]; self.burst(at, -0.35, true);
                self.hp[1] = (self.hp[1] - dmg[0]).max(0); self.events.push(format!("hit,1,{},{}", dmg[0], self.hp[1]));
            }
            if crossed(b_hit_t) {
                self.stop = 0.07; self.shake = 0.8; self.flash = 0.25; self.units[0].flash = 1.0;
                let at = [pa[0] + 20.0, pa[1] - 0.6 * self.units[0].rig.h * sc]; self.burst(at, std::f32::consts::PI + 0.35, false);
                self.hp[0] = (self.hp[0] - dmg[1]).max(0); self.events.push(format!("hit,0,{},{}", dmg[1], self.hp[0]));
            }
            if bt < prev { self.hp = [100, 100]; self.events.push("reset".into()); }
            let in_a = bt >= aa && bt < aa + a_atk.len; let in_b = bt >= ba && bt < ba + b_atk.len;
            let pose_a = if in_a { self.pose(0, "attack", bt - aa, None) } else { self.pose(0, "idle", self.t % self.units[0].anims["idle"].len, Some(("hit", bt - b_hit_t))) };
            let pose_b = if in_b { self.pose(1, "attack", bt - ba, None) } else { self.pose(1, "idle", (self.t + 0.6) % self.units[1].anims["idle"].len, Some(("hit", bt - a_hit_t))) };
            // camera: push in toward the fight during an attack
            let want = if in_a || in_b { 1.07 } else { 1.0 };
            self.zoom += (want - self.zoom) * (1.0 - (-dt * 5.0).exp());
            let shake = [(self.t * 83.0).sin() * 10.0 * self.shake * self.shake, (self.t * 71.0).cos() * 8.0 * self.shake * self.shake];
            let focus = [(pa[0] + pb[0]) * 0.5, pa[1] - 150.0];
            let zm = self.zoom;
            let cam = move |p: [f32; 2], par: f32| { let z = 1.0 + (zm - 1.0) * par;
                [(p[0] - focus[0]) * z + focus[0] + shake[0] * par, (p[1] - focus[1]) * z + focus[1] + shake[1] * par] };
            // background: cover the view, slight parallax
            let bgs = self.texs[0].1; let s = (VIEW[0] / bgs[0]).max(VIEW[1] / bgs[1]) * 1.04;
            let c = cam([VIEW[0] * 0.5, VIEW[1] * 0.5 - 10.0], 0.45);
            Engine::quad(&mut v, &mut ix, c, bgs[0] * s * 0.5 * (1.0 + (self.zoom - 1.0) * 0.45), bgs[1] * s * 0.5 * (1.0 + (self.zoom - 1.0) * 0.45), 0.0, full, [1.0; 4]);
            cut(&mut draws, &ix, 0, false);
            // shadows
            let dxa = pose_a.get("dx").copied().unwrap_or(0.0) * sc; let dxb = pose_b.get("dx").copied().unwrap_or(0.0) * sc;
            for (p, dx, wdt_) in [(pa, dxa, 120.0), (pb, dxb, 140.0)] {
                let c = cam([p[0] + dx, p[1] + 4.0], 1.0);
                Engine::quad(&mut v, &mut ix, c, wdt_ * self.zoom, 18.0 * self.zoom, 0.0, full, [0.0, 0.0, 0.0, 0.55]);
            }
            cut(&mut draws, &ix, 4, false);
            // units: a camera affine; place = cam * T(feet) * S * T(-rig feet)
            let z = self.zoom;
            let mk = |p: [f32; 2], f: [f32; 2], s: f32| {
                let cp = cam(p, 1.0);
                Aff { a: s * z, b: 0.0, c: 0.0, d: s.abs() * z, x: cp[0] - s * z * f[0], y: cp[1] - s.abs() * z * f[1] }
            };
            let fa = self.units[0].rig.feet; let fb = self.units[1].rig.feet;
            let ca = 1.0 + self.units[0].flash * 0.0; let fla = self.units[0].flash; let flb = self.units[1].flash;
            let tipa = self.emit_unit(&mut v, &mut ix, 0, &pose_a, &mk(pa, fa, sc), [ca, ca, ca, 1.0], [fla * 0.6, fla * 0.2, fla * 0.15, 0.0]);
            cut(&mut draws, &ix, 2, false);
            let tipb = self.emit_unit(&mut v, &mut ix, 1, &pose_b, &mk(pb, fb, sc), [1.0; 4], [flb * 0.6, flb * 0.45, flb * 0.3, 0.0]);
            cut(&mut draws, &ix, 3, false);
            // dust when dashing
            if wdt > 0.0 {
                let ddx = |ui: usize, at: f32, inn: bool, ta: f32| if inn { let a = &self.units[ui].anims["attack"];
                    let x0 = sample(a, ta).get("dx").copied().unwrap_or(0.0); let x1 = sample(a, ta + 0.02).get("dx").copied().unwrap_or(0.0); (x1 - x0).abs() > 4.0 && at >= 0.0 } else { false };
                let (da, db) = (ddx(0, bt - aa, in_a, bt - aa), ddx(1, bt - ba, in_b, bt - ba));
                if da { self.dust([pa[0] + dxa, pa[1]], 1.0); }
                if db { self.dust([pb[0] + dxb, pb[1]], -1.0); }
            }
            // slash ribbons from the blade / claw tip
            for (ui, inn, ta, tip, col) in [(0usize, in_a, bt - aa, tipa, [1.0, 0.86, 0.6, 1.0]), (1, in_b, bt - ba, tipb, [0.75, 0.9, 1.0, 1.0])] {
                let tr = self.units[ui].anims["attack"].trail;
                let on = inn && ta >= tr[0] && ta <= tr[1] + 0.12;
                let u = &mut self.units[ui];
                if on { if wdt > 0.0 || u.trail.is_empty() { u.trail.push(tip); } if u.trail.len() > 9 { u.trail.remove(0); } } else { u.trail.clear(); }
                if u.trail.len() >= 3 && ta <= tr[1] + 0.12 {
                    let n = u.trail.len(); let base = v.len() as u32;
                    for (k, p) in u.trail.iter().enumerate() {
                        let q = if k + 1 < n { u.trail[k + 1] } else { *p }; let r = if k > 0 { u.trail[k - 1] } else { *p };
                        let (mut nx, mut ny) = (q[1] - r[1], -(q[0] - r[0])); let l = (nx * nx + ny * ny).sqrt().max(1e-3); nx /= l; ny /= l;
                        let f = k as f32 / (n - 1) as f32; let wdh = 44.0 * f;
                        let fade = if ta > tr[1] { 1.0 - (ta - tr[1]) / 0.12 } else { 1.0 };
                        let a = f * fade; let c = [col[0] * a, col[1] * a, col[2] * a, 0.0];
                        v.push(Vtx { pos: [p[0] + nx * wdh, p[1] + ny * wdh], uv: [glow[0], glow[1]], color: c, add: [0.0; 4], fx: [0.0; 4], rim: [0.0; 4] });
                        v.push(Vtx { pos: [p[0] - nx * wdh * 0.3, p[1] - ny * wdh * 0.3], uv: [glow[0], glow[1]], color: c, add: [0.0; 4], fx: [0.0; 4], rim: [0.0; 4] });
                    }
                    for k in 0..(n as u32 - 1) { let a0 = base + k * 2; ix.extend_from_slice(&[a0, a0 + 1, a0 + 3, a0, a0 + 3, a0 + 2]); }
                }
            }
            cut(&mut draws, &ix, 4, true);
            // particles
            for add in [false, true] {
                for p in self.parts.iter().filter(|p| p.add == add) {
                    let k = (p.age / p.life).clamp(0.0, 1.0);
                    let c: Vec<f32> = (0..4).map(|i| p.c0[i] + (p.c1[i] - p.c0[i]) * k).collect();
                    let sz = if p.size > 60.0 { p.size * (0.4 + k * 1.2) } else { p.size * (1.0 - 0.4 * k) };
                    let sp = (p.v[0] * p.v[0] + p.v[1] * p.v[1]).sqrt(); let st = if add && p.size < 60.0 { (1.0 + sp / 300.0).min(4.0) } else { 1.0 };
                    let rot = p.v[1].atan2(p.v[0]);
                    let pp = cam(p.p, 1.0);
                    Engine::quad(&mut v, &mut ix, pp, sz * st, sz, rot, full, [c[0] * c[3], c[1] * c[3], c[2] * c[3], if add { 0.0 } else { c[3] }]);
                }
                cut(&mut draws, &ix, 4, add);
            }
        } else {
            // ---------- map ----------
            let m = &self.show.map; let sc = m.scale;
            let path = m.path.clone(); let n = path.len();
            let seglen: Vec<f32> = (0..n - 1).map(|i| ((path[i + 1][0] - path[i][0]).powi(2) + (path[i + 1][1] - path[i][1]).powi(2)).sqrt()).collect();
            let total: f32 = seglen.iter().sum();
            self.mt += wdt; let mut d = (self.mt * m.speed).min(total);
            if d >= total && !self.met { self.met = true; self.events.push("encounter".into()); }
            let mut i = 0; while i < n - 2 && d > seglen[i] { d -= seglen[i]; i += 1; }
            let u = (d / seglen[i]).clamp(0.0, 1.0);
            let pos = [path[i][0] + (path[i + 1][0] - path[i][0]) * u, path[i][1] + (path[i + 1][1] - path[i][1]) * u];
            let dirx = path[i + 1][0] - path[i][0]; if dirx.abs() > 1.0 { self.party_face = dirx.signum(); }
            let moving = !self.met;
            let step = ((pos[0] - self.party[0]).powi(2) + (pos[1] - self.party[1]).powi(2)).sqrt();
            self.walked += step; self.party = pos;
            if self.trail_pts.is_empty() || self.walked > 34.0 { self.trail_pts.push(pos); self.walked = 0.0; if self.trail_pts.len() > 31 { self.trail_pts.remove(0); } }
            trail_u.push([path[0][0], path[0][1], m.sight * 1.6, 0.0]);   // the camp the party left: known ground
            for p in self.trail_pts.iter().take(30) { trail_u.push([p[0], p[1], m.sight * 0.95, 0.0]); }
            trail_u.push([pos[0], pos[1], m.sight, 1.0]);
            // map picture
            let ms = self.texs[1].1; let s = (VIEW[0] / ms[0]).max(VIEW[1] / ms[1]);
            Engine::quad(&mut v, &mut ix, [VIEW[0] * 0.5, VIEW[1] * 0.5], ms[0] * s * 0.5, ms[1] * s * 0.5, 0.0, full, [1.0; 4]);
            cut(&mut draws, &ix, 1, false);
            // shadows + POI glows
            for (p, r) in [(pos, 26.0), (m.ghoul, 30.0)] { Engine::quad(&mut v, &mut ix, [p[0], p[1] + 2.0], r, r * 0.3, 0.0, full, [0.0, 0.0, 0.0, 0.6]); }
            cut(&mut draws, &ix, 4, false);
            for (k, p) in m.pois.iter().enumerate() {
                let pulse = 0.6 + 0.4 * (self.t * 2.4 + k as f32 * 1.7).sin();
                Engine::quad(&mut v, &mut ix, *p, 34.0 * (0.9 + 0.2 * pulse), 34.0 * (0.9 + 0.2 * pulse), 0.0, full, if k == 2 { [1.0 * pulse, 0.12 * pulse, 0.08 * pulse, 0.0] } else { [1.0 * pulse * 0.8, 0.62 * pulse * 0.8, 0.22 * pulse * 0.8, 0.0] });
            }
            cut(&mut draws, &ix, 4, true);
            if self.juice.ready {
                // route A: still picture + bob; drawn height = the old rig height on the map
                if moving { self.juice.map_dist += step; }
                let (hg, ha) = (self.units[1].rig.feet[1] * sc, self.units[0].rig.feet[1] * sc);
                let (gpos, face) = (m.ghoul, self.party_face);
                self.map_still(&mut v, &mut ix, &mut draws, 1, gpos, hg, -1.0, false);
                self.map_still(&mut v, &mut ix, &mut draws, 0, pos, ha, face, moving);
            } else {
                // ghoul (idle) and the party (walk); small units use the same rigs
                let pg = self.pose(1, "idle", self.t % self.units[1].anims["idle"].len, None);
                let fg = self.units[1].rig.feet;
                let place_g = Aff { a: sc, b: 0.0, c: 0.0, d: sc, x: m.ghoul[0] - sc * fg[0], y: m.ghoul[1] - sc * fg[1] };
                self.emit_unit(&mut v, &mut ix, 1, &pg, &place_g, [1.0; 4], [0.0; 4]);
                cut(&mut draws, &ix, 3, false);
                let pw = if moving { self.pose(0, "walk", self.t % self.units[0].anims["walk"].len, None) } else { self.pose(0, "idle", self.t % self.units[0].anims["idle"].len, None) };
                let fa = self.units[0].rig.feet; let sx = sc * self.party_face;
                let place_a = Aff { a: sx, b: 0.0, c: 0.0, d: sc, x: pos[0] - sx * fa[0], y: pos[1] - sc * fa[1] };
                self.emit_unit(&mut v, &mut ix, 0, &pw, &place_a, [1.0; 4], [0.0; 4]);
                cut(&mut draws, &ix, 2, false);
            }
        }

        let nv = v.len().min(MAXV); let ni = ix.len();
        self.queue.write_buffer(&self.vbuf, 0, bytemuck::cast_slice(&v[..nv]));
        self.queue.write_buffer(&self.ibuf, 0, bytemuck::cast_slice(&ix[..ni.min(MAXV * 3)]));
        let scale = (w as f32 / VIEW[0]).min(h as f32 / VIEW[1]);
        let off = [(w as f32 - VIEW[0] * scale) / 2.0, (h as f32 - VIEW[1] * scale) / 2.0];
        let mut g = Globals { view: [VIEW[0], VIEW[1], scale, if self.mode == 1 { 1.0 } else { 0.0 }], offset: [off[0], off[1], w as f32, h as f32],
            misc: [self.t, self.flash * 0.35, self.show.map.sight, trail_u.len() as f32],
            hexo: [20.0, 12.0, self.show.map.hex_r, 0.22], grade: if self.mode == 0 { [0.04, 0.10, 0.55, 1.08] } else { [0.03, 0.06, 0.45, 1.0] },
            shock: [0.0; 4], post: [0.0; 4], trail: [[0.0; 4]; 32], cam: [[0.0; 4]; 4], sp: [0.0; 4] };
        if self.mode == 0 && self.juice.ready {
            if self.fx_on("shock") { g.shock = self.juice.shock; }
            g.post = [if self.fx_on("chroma") { self.juice.chroma } else { 0.0 }, if self.fx_on("bloom") { 1.0 } else { 0.0 }, 0.0, 0.0];
            if !self.fx_on("vignette") { g.grade[2] = 0.0; }
        }
        if self.mode == 2 { g.grade = [0.03, 0.06, 0.28, 1.08]; g.post = [0.0, 1.0, 0.0, 0.0]; }
        if self.mode == 3 {
            // the whole canvas, no letterbox; a light vignette only
            g.view = [w as f32, h as f32, 1.0, 0.0]; g.offset = [0.0, 0.0, w as f32, h as f32]; g.grade = [0.0, 0.0, 0.18, 1.0]; g.post = [0.0; 4]; g.misc[1] = 0.0;
            if self.space.len() >= 16 { let s = &self.space; g.cam = [[s[0], s[1], s[2], 0.0], [s[3], s[4], s[5], 0.0], [s[6], s[7], s[8], 0.0], [s[9], s[10], s[11], 0.0]]; g.sp = [s[12], s[13], s[14], s[15]]; }
        }
        for (k, t) in trail_u.iter().take(32).enumerate() { g.trail[k] = *t; }
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => { self.surface.configure(&self.device, &self.config); return; }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        let clear = wgpu::Color { r: 0.05, g: 0.05, b: 0.06, a: 1.0 };
        {
            let st = self.scene_tex.as_ref().unwrap();
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: st, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store } })], ..Default::default() });
            pass.set_vertex_buffer(0, self.vbuf.slice(..)); pass.set_index_buffer(self.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            for d in &draws {
                if (d.i0 + d.n) as usize > MAXV * 3 { break; }
                if d.k == 1 { pass.set_pipeline(&self.space_pipe); pass.set_bind_group(0, &self.texs[0].0, &[]); pass.draw(0..3, 0..1); continue; }
                pass.set_pipeline(match d.k { 2 => &self.planet_pipe, 3 => &self.star_pipe, _ => if d.add { &self.add_pipe } else { &self.alpha_pipe } });
                pass.set_bind_group(0, &self.texs[d.tex].0, &[]);
                pass.draw_indexed(d.i0..d.i0 + d.n, 0, 0..1);
            }
        }
        {
            let gv = self.glow_view.as_ref().unwrap();
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: gv, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
            if (self.mode == 0 && self.juice.ready) || self.mode == 2 {
                pass.set_vertex_buffer(0, self.vbuf.slice(..)); pass.set_index_buffer(self.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&self.add_pipe);
                for d in draws.iter().filter(|d| d.add) {
                    if (d.i0 + d.n) as usize > MAXV * 3 { break; }
                    pass.set_bind_group(0, &self.texs[d.tex].0, &[]);
                    pass.draw_indexed(d.i0..d.i0 + d.n, 0, 0..1);
                }
            }
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store } })], ..Default::default() });
            pass.set_pipeline(&self.post_pipe); pass.set_bind_group(0, self.post_bg.as_ref().unwrap(), &[]); pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
    }
}

fn param(name: &str) -> Option<String> {
    let s = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&s).ok()?.get(name)
}
fn js(e: impl std::fmt::Display) -> JsValue { JsValue::from_str(&e.to_string()) }

#[wasm_bindgen]
pub async fn start(canvas: web_sys::HtmlCanvasElement, rigs_json: String, anims_json: String, show_json: String) -> Result<Engine, JsValue> {
    let mut rigs: HashMap<String, Rig> = serde_json::from_str(&rigs_json).map_err(js)?;
    let mut anims: HashMap<String, HashMap<String, Anim>> = serde_json::from_str(&anims_json).map_err(js)?;
    let show: Show = serde_json::from_str(&show_json).map_err(js)?;
    let force_gl = param("gl").is_some();
    let mut idesc = wgpu::InstanceDescriptor::new_without_display_handle();
    idesc.backends = if force_gl { wgpu::Backends::GL } else { wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL };
    let instance = wgpu::util::new_instance_with_webgpu_detection(idesc).await;
    let (cw, ch) = (canvas.width().max(1), canvas.height().max(1));
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(js)?;
    let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface), force_fallback_adapter: false, apply_limit_buckets: false }).await.map_err(js)?;
    let info = adapter.get_info();
    let limits = if info.backend == wgpu::Backend::BrowserWebGpu { wgpu::Limits::downlevel_defaults() } else { wgpu::Limits::downlevel_webgl2_defaults() }.using_resolution(adapter.limits());
    let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() }).await.map_err(js)?;
    let mut config = surface.get_default_config(&adapter, cw, ch).ok_or_else(|| js("no surface config"))?;
    let caps = surface.get_capabilities(&adapter);
    if let Some(f) = caps.formats.iter().find(|f| f.remove_srgb_suffix() == **f) { config.format = *f; }
    config.present_mode = wgpu::PresentMode::Fifo;
    surface.configure(&device, &config);

    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("poc.wgsl").into()) });
    let globals = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: std::mem::size_of::<Globals>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear, address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default() });
    let vis = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
        wgpu::BindGroupLayoutEntry { binding: 0, visibility: vis, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
        wgpu::BindGroupLayoutEntry { binding: 1, visibility: vis, count: None, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false } },
        wgpu::BindGroupLayoutEntry { binding: 2, visibility: vis, count: None, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering) }] });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
        wgpu::BindGroupLayoutEntry { binding: 0, visibility: vis, count: None, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None } },
        wgpu::BindGroupLayoutEntry { binding: 1, visibility: vis, count: None, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false } },
        wgpu::BindGroupLayoutEntry { binding: 2, visibility: vis, count: None, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering) },
        wgpu::BindGroupLayoutEntry { binding: 3, visibility: vis, count: None, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false } }] });
    let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&post_bgl)], immediate_size: 0 });
    let premul = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
    let add = wgpu::BlendState { color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add } };
    let vattrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
    let pipe = |vs: &str, fs: &str, bufs: &[wgpu::VertexBufferLayout], fmt: wgpu::TextureFormat, blend: wgpu::BlendState, layout: &wgpu::PipelineLayout| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: None, layout: Some(layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &bufs.iter().cloned().map(Some).collect::<Vec<_>>() },
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: fmt, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: None })
    };
    let vl = [wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vtx>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &vattrs }];
    let alpha_pipe = pipe("vs_sprite", "fs_sprite", &vl, wgpu::TextureFormat::Rgba8Unorm, premul, &layout);
    let add_pipe = pipe("vs_sprite", "fs_sprite", &vl, wgpu::TextureFormat::Rgba8Unorm, add, &layout);
    let post_pipe = pipe("vs_full", "fs_post", &[], config.format, wgpu::BlendState::REPLACE, &post_layout);
    // space mode: its own shader module (space.wgsl), the same bind group and vertex layout
    let smod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("space"), source: wgpu::ShaderSource::Wgsl(include_str!("space.wgsl").into()) });
    let spipe = |vs: &str, fs: &str, bufs: &[wgpu::VertexBufferLayout], blend: wgpu::BlendState| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: None, layout: Some(&layout),
            vertex: wgpu::VertexState { module: &smod, entry_point: Some(vs), compilation_options: Default::default(), buffers: &bufs.iter().cloned().map(Some).collect::<Vec<_>>() },
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &smod, entry_point: Some(fs), compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None, cache: None })
    };
    let space_pipe = spipe("vs_space", "fs_space", &[], wgpu::BlendState::REPLACE);
    let planet_pipe = spipe("vs_body", "fs_planet", &vl, premul);
    let star_pipe = spipe("vs_body", "fs_star", &vl, premul);
    let vbuf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (MAXV * std::mem::size_of::<Vtx>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let ibuf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (MAXV * 3 * 4) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });

    // units: blade / claw tip = the vertex of the lower weapon-arm bone that lies farthest from its elbow
    let mut units = vec![];
    for (k, (name, tex)) in [("survivor", 2usize), ("ghoul", 3usize)].iter().enumerate() {
        let rig = rigs.remove(*name).ok_or_else(|| js(format!("no rig {name}")))?;
        let an = anims.remove(*name).ok_or_else(|| js(format!("no anims {name}")))?;
        let _ = k; let arm = rig.tip_bone.clone().unwrap_or_else(|| "arm_b_l".to_string()); let arm = arm.as_str();
        let tb = rig.bones.iter().position(|b| b.name == arm).unwrap_or(0);
        let el = rig.bones[tb].head;
        let mut best = (0.0f32, [0.0f32; 2]);
        for (i, p) in rig.verts.iter().enumerate() {
            if rig.bi[i][0] == tb && rig.bw[i][0] > 0.6 { let d = (p[0] - el[0]).hypot(p[1] - el[1]); if d > best.0 { best = (d, *p); } }
        }
        if let Some(t) = rig.tip { best.1 = t; }
        units.push(Unit { rig, tex: *tex, anims: an, tip: best.1, tip_bone: tb, flash: 0.0, trail: vec![] });
    }
    let _ = units.iter().map(|u| u.tex).count();
    let freeze = param("freeze").and_then(|s| s.parse().ok()).unwrap_or(-1.0);
    let mode = param("mode").map(|m| if m == "map" { 1 } else { 0 }).unwrap_or(0);
    let backend = match info.backend { wgpu::Backend::BrowserWebGpu => "WebGPU", wgpu::Backend::Gl => "WebGL2", _ => "?" }.to_string();
    let party = show.map.path[0];
    Ok(Engine { device, queue, surface, config, alpha_pipe, add_pipe, post_pipe, space_pipe, planet_pipe, star_pipe, space: vec![], bodies: vec![], bgl, sampler, globals, texs: vec![], owned: HashMap::new(), post_bg: None, scene_tex: None,
        vbuf, ibuf, show, units, parts: vec![], rng: Rng(0x9E3779B97F4A7C15), backend, mode, t: 0.0, bt: 0.0, mt: 0.0, last: 0.0, freeze,
        stop: 0.0, shake: 0.0, flash: 0.0, events: vec![], trail_pts: vec![], party, party_face: 1.0, walked: 0.0, met: false, zoom: 1.0, hp: [100, 100],
        post_bgl, glow_view: None, juice: Juice::default(), fx: u32::MAX, tex_names: HashMap::new(), scene: vec![] })
}
