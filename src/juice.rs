//! Route A battle (2026-12-15): one whole still picture per unit; all motion and light from code.
//! Features added to our engine for what PixiJS had: named textures (asset loader), frame clips from sheets,
//! bitmap text for numbers, per-sprite effects (rim light, hit flash, dissolve, blur glow), and the screen
//! effects (bloom on the effect layer, shockwave, chroma, vignette). Clip timings follow the measured table:
//! idle 6 fps, dash 12 fps (stretch 0.92), attack 16 fps, ultimate cast 9 fps, death 11 fps, VFX 14.1 fps.
use super::*;

pub const FX_NAMES: [&str; 15] = ["rim", "glow", "aura", "ring", "squash", "idle", "shake", "hitstop", "flash", "numbers", "vfx", "chroma", "shock", "bloom", "vignette"];
pub fn fx_bit(name: &str) -> Option<u32> { FX_NAMES.iter().position(|n| *n == name).map(|i| 1u32 << i) }

#[derive(Deserialize, Clone)]
pub struct StillDef { pub w: f32, pub h: f32, pub feet: [f32; 2], pub drawn_h: f32, pub rim: [f32; 3], #[serde(default)] pub frames: Option<FrameSet> }
/// route B: drawn animation frames in one sheet, at the still's pixel scale (so drawn_h / h still holds).
/// idle and attack: [first cell, count, fps]
#[derive(Deserialize, Clone)]
pub struct FrameSet { pub file: String, pub cell: [f32; 2], pub cols: u32, pub size: [f32; 2], pub feet: [f32; 2], pub idle: [f32; 3], pub attack: [f32; 3], #[serde(skip)] pub tex: usize }

pub struct Sheet { pub tex: usize, pub cell: f32, pub cols: u32, pub n: u32, pub fps: f32, pub size: f32 }
pub struct Clip { pub sheet: usize, pub t: f32, pub p: [f32; 2], pub scale: [f32; 2], pub tint: [f32; 3] }
pub struct Font { pub tex: usize, pub h: f32, pub w: f32, pub glyphs: HashMap<char, [f32; 5]> }
pub struct Num { pub text: String, pub p: [f32; 2], pub age: f32, pub big: bool, pub color: [f32; 3] }

pub struct Actor {
    pub tex: usize, pub def: StillDef, pub home: [f32; 2], pub x: f32, pub face: f32,
    pub flash: f32, pub shake_t: f32, pub stretch: f32, pub lean: f32, pub dissolve: f32, pub charged: f32, pub kb: f32, pub time: f32, pub hp: i32,
    pub atk: i32,   // attack frame shown now (route B), -1 = idle loop
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Attack, Ult, Death }
pub struct Act { pub kind: Kind, pub who: usize, pub t: f32, pub fired: u32 }

#[derive(Default)]
pub struct Juice {
    pub ready: bool, pub actors: Vec<Actor>, pub act: Option<Act>, pub queue: Vec<(Kind, usize)>,
    pub auto: bool, pub auto_t: f32, pub auto_i: usize,
    pub clips: Vec<Clip>, pub sheets: Vec<Sheet>, pub nums: Vec<Num>, pub font: Option<Font>,
    pub map_dist: f32, pub aura_tex: usize, pub ring_tex: usize, pub dim: f32, pub shock: [f32; 4], pub shock_t: f32, pub chroma: f32,
}

// death comes only when HP reaches 0 (impact queues it); the Death button tests it by hand
const AUTO_SEQ: [(Kind, usize); 5] = [(Kind::Attack, 0), (Kind::Attack, 1), (Kind::Attack, 0), (Kind::Ult, 0), (Kind::Attack, 1)];
const DASH: f32 = 0.18;      // 3 attack frames at 12 fps, held
const WIND: f32 = 0.08;      // attack 16 fps: wind up
const STRIKE: f32 = 0.05;    // strike
const BACK: f32 = 0.26;
const CHARGE: f32 = 0.7;     // ultimate cast at 9 fps
const SLASH_N: u32 = 14;     // VFX sheet frames at 14.1 fps

fn ease_out(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }

/// RGBA canvas for textures made in code (white shapes; tinted when drawn)
struct Canvas { w: u32, h: u32, px: Vec<u8> }
impl Canvas {
    fn new(w: u32, h: u32) -> Self { Canvas { w, h, px: vec![0; (w * h * 4) as usize] } }
    fn dot(&mut self, x: f32, y: f32, a: f32) {
        let (x, y) = (x.round() as i32, y.round() as i32);
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { return; }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize; let v = (a.clamp(0.0, 1.0) * 255.0) as u8;
        self.px[i] = 255; self.px[i + 1] = 255; self.px[i + 2] = 255; self.px[i + 3] = self.px[i + 3].max(v);
    }
}

impl Engine {
    pub(crate) fn fx_on(&self, name: &str) -> bool { fx_bit(name).map(|b| self.fx & b != 0).unwrap_or(false) }

    /// aura, ground ring and the slash sheet, drawn by code
    fn make_fx_textures(&mut self) {
        let mut a = Canvas::new(128, 128);
        for y in 0..128 { for x in 0..128 {
            let dx = (x as f32 - 64.0) / (18.0 + y as f32 / 128.0 * 30.0); let dy = (y as f32 - 88.0) / 60.0; let d = dx * dx + dy * dy;
            if d < 1.0 { a.dot(x as f32, y as f32, (1.0 - d) * 0.8); }
        } }
        self.juice.aura_tex = self.add_texture(128, 128, a.px);
        let mut r = Canvas::new(128, 128);
        for i in 0..1440 { let an = i as f32 / 1440.0 * std::f32::consts::TAU;
            for k in 0..3 { r.dot(64.0 + an.cos() * (58.0 + k as f32 * 0.7), 64.0 + an.sin() * (58.0 + k as f32 * 0.7), 0.9); }
            r.dot(64.0 + an.cos() * 48.0, 64.0 + an.sin() * 48.0, 0.7); }
        for d in 0..12 { let an = d as f32 / 12.0 * std::f32::consts::TAU; let (cx, cy) = (64.0 + an.cos() * 53.0, 64.0 + an.sin() * 53.0);
            for oy in -2..2 { for ox in -2..2 { r.dot(cx + ox as f32, cy + oy as f32, 0.95); } } }
        self.juice.ring_tex = self.add_texture(128, 128, r.px);
        // slash sheet: 14 frames of 128 px in a 4 x 4 grid, a crescent that grows and thins
        let cell = 128u32; let cols = 4u32; let mut s = Canvas::new(cell * cols, cell * cols);
        for f in 0..SLASH_N {
            let (ox, oy) = ((f % cols * cell) as f32, (f / cols * cell) as f32);
            let t = f as f32 / (SLASH_N - 1) as f32; let a0 = -2.4 + t * 0.6; let a1 = a0 + 0.6 + t * 2.4;
            let rr = 30.0 + t * 22.0; let thick = (14.0 * (1.0 - t)).max(1.0);
            for i in 0..260 { let an = a0 + (a1 - a0) * i as f32 / 259.0; let taper = (std::f32::consts::PI * i as f32 / 259.0).sin();
                let mut k = 0.0; while k < thick * taper { let rad = rr - k;
                    s.dot(ox + 64.0 + an.cos() * rad, oy + 64.0 + an.sin() * rad, (1.0 - k / (thick + 1.0)) * (1.0 - t * 0.7)); k += 1.0; } }
            for _ in 0..((18.0 * (1.0 - t)) as i32) { let an = self.rng.f() * 6.28; let rad = rr + self.rng.f() * 20.0 * t;
                s.dot(ox + 64.0 + an.cos() * rad, oy + 64.0 + an.sin() * rad, 0.9); }
        }
        let tex = self.add_texture(cell * cols, cell * cols, s.px);
        self.juice.sheets.push(Sheet { tex, cell: cell as f32, cols, n: SLASH_N, fps: 14.1, size: (cell * cols) as f32 });
    }

    pub(crate) fn setup_actors(&mut self, stills: HashMap<String, StillDef>) -> Result<(), String> {
        let b = &self.show.battle; let (pa, pb) = (b.a, b.b);
        self.make_fx_textures();
        for (k, (name, home, face)) in [("survivor", pa, 1.0f32), ("ghoul", pb, -1.0f32)].iter().enumerate() {
            let mut def = stills.get(*name).cloned().ok_or(format!("no still {name}"))?;
            if let Some(fs) = def.frames.as_mut() { fs.tex = *self.tex_names.get(&fs.file).ok_or(format!("no texture {}", fs.file))?; }
            let tex = *self.tex_names.get(&format!("{name}_still.png")).ok_or(format!("no texture {name}_still.png"))?;
            self.juice.actors.push(Actor { tex, def, home: *home, x: home[0], face: *face, flash: 0.0, shake_t: 0.0, stretch: 0.0, lean: 0.0,
                dissolve: 0.0, charged: 0.0, kb: 0.0, time: k as f32 * 0.7, hp: 100, atk: -1 });
        }
        self.juice.ready = true; self.juice.auto = true; self.juice.auto_t = 1.2;
        Ok(())
    }

    /// map walk, route A (owner 2026-12-15: "the map should use the still + bob too"): the whole still picture,
    /// a step bob tied to the distance walked (no sliding), squash on each foot contact, a small forward lean;
    /// idle breathing at 6 fps when standing. Height matches the old rig on the map (rig feet height x map scale).
    pub(crate) fn map_still(&self, v: &mut Vec<Vtx>, ix: &mut Vec<u32>, draws: &mut Vec<Draw>, ai: usize, feet: [f32; 2], dh: f32, face: f32, moving: bool) {
        let u = &self.juice.actors[ai]; let full = [0.0, 0.0, 1.0, 1.0];
        let (bob, squash, lean) = if moving {
            const STRIDE: f32 = 22.0;   // map px per step: 70 px/s walk = 3.2 steps/s
            let ph = (self.juice.map_dist / STRIDE).fract(); let phq = (ph * 4.0).floor() / 4.0;   // 4 poses per step (12.7 fps at 3.2 steps/s)
            let up = (phq * std::f32::consts::PI).sin();
            (-up * dh * 0.035, (1.0 - up) * 0.045, 0.07)
        } else {
            let tq = ((self.t + ai as f32 * 0.7) * 6.0).floor() / 6.0; (0.0, -(tq * 2.2).sin() * 0.018, 0.0)
        };
        let sc = dh / u.def.feet[1]; let a_ = 1.0 - squash; let (sx, sy) = (sc * (2.0 - a_) * face, sc * a_);
        let (sn, cs) = (lean * face).sin_cos();
        let pts = [(0.0, 0.0), (u.def.w, 0.0), (u.def.w, u.def.h), (0.0, u.def.h)];
        let mut o = [[0.0f32; 2]; 4];
        for (k, &(px, py)) in pts.iter().enumerate() {
            let lx = (px - u.def.feet[0]) * sx; let ly = (py - u.def.feet[1]) * sy;
            o[k] = [feet[0] + cs * lx - sn * ly, feet[1] + bob + sn * lx + cs * ly];
        }
        let _ = full;
        quad4(v, ix, o, [0.0, 0.0, 1.0, 1.0], [1.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]);
        cut(draws, ix, u.tex, false);
    }

    pub(crate) fn queue_act(&mut self, kind: Kind, who: usize) {
        if self.juice.queue.len() < 4 { self.juice.queue.push((kind, who)); }
    }

    fn impact(&mut self, att: usize, ult: bool, last: bool) {
        let def = 1 - att;
        let (dx, dy, dh) = { let d = &self.juice.actors[def]; (d.x, d.home[1], d.def.drawn_h) };
        let face = self.juice.actors[att].face; let rim = self.juice.actors[att].def.rim;
        let chest = [dx - face * 10.0, dy - dh * 0.55];
        { let d = &mut self.juice.actors[def]; d.flash = 1.0; d.shake_t = 0.2; d.kb = 0.12; }
        if self.fx_on("hitstop") { self.stop = if ult { 0.11 } else { 0.07 }; }
        if self.fx_on("shake") { self.shake = if ult { 1.0 } else { 0.6 }; }
        if self.fx_on("vfx") {
            let s = if ult { 3.6 } else { 2.6 };
            self.juice.clips.push(Clip { sheet: 0, t: 0.0, p: chest, scale: [s * face, s], tint: if ult { rim } else { [1.0, 1.0, 1.0] } });
            self.burst(chest, if face > 0.0 { -0.35 } else { std::f32::consts::PI + 0.35 }, att == 0);
        }
        if self.fx_on("chroma") { self.juice.chroma = if ult { 1.4 } else { 0.6 }; }
        if ult && last && self.fx_on("shock") { self.juice.shock = [chest[0], chest[1], 0.0, 34.0]; self.juice.shock_t = 0.0; }
        let dmg = if ult { 10 + (self.rng.f() * 5.0) as i32 } else { 9 + (self.rng.f() * 6.0) as i32 };
        let hp = { let d = &mut self.juice.actors[def]; d.hp = (d.hp - dmg).max(0); d.hp };
        if self.fx_on("numbers") {
            let color = if def == 0 { [1.0, 0.54, 0.45] } else if ult { [1.0, 0.83, 0.3] } else { [1.0, 0.6, 0.25] };
            let jit = (self.rng.f() - 0.5) * 40.0;
            self.juice.nums.push(Num { text: format!("{}-{}", if ult { "✦" } else { "" }, dmg), p: [dx + jit, dy - dh - 30.0], age: 0.0, big: ult, color });
        }
        self.events.push(format!("hit,{},{},{}", def, dmg, hp));
        if hp == 0 { self.juice.queue.insert(0, (Kind::Death, def)); }
    }

    /// run the current action on the world clock (frozen during hit stop)
    fn step_act(&mut self, wdt: f32) {
        if self.juice.act.is_none() {
            if !self.juice.queue.is_empty() { let (kind, who) = self.juice.queue.remove(0); self.juice.act = Some(Act { kind, who, t: 0.0, fired: 0 }); }
            else if self.juice.auto { self.juice.auto_t -= wdt; if self.juice.auto_t <= 0.0 {
                let (kind, who) = AUTO_SEQ[self.juice.auto_i % AUTO_SEQ.len()]; self.juice.auto_i += 1; self.juice.auto_t = 1.0;
                self.juice.act = Some(Act { kind, who, t: 0.0, fired: 0 }); } }
        }
        let Some(mut a) = self.juice.act.take() else { return };
        let prev = a.t; a.t += wdt; let t = a.t;
        let crossed = |x: f32| prev < x && t >= x;
        let mut done = false;
        match a.kind {
            Kind::Attack | Kind::Ult => {
                let ult = a.kind == Kind::Ult; let att = a.who; let def = 1 - att;
                let face = self.juice.actors[att].face; let home = self.juice.actors[att].home[0];
                let tx = self.juice.actors[def].home[0] - face * 230.0;
                let c0 = if ult { CHARGE } else { 0.0 };
                let gap = if ult { 0.16 } else { 0.10 }; let per = WIND + STRIKE + gap; let hits = if ult { 3 } else { 1 };
                let r0 = c0 + DASH + hits as f32 * per; let end = r0 + BACK + if ult { 0.3 } else { 0.0 };
                if ult && t < c0 { let k = t / CHARGE; let u = &mut self.juice.actors[att];
                    u.charged = 1.0; u.lean = -0.08 * k; u.stretch = -0.06 * (k * std::f32::consts::PI).sin(); self.juice.dim = (k / 0.57).min(1.0) * 0.45; }
                if ult && crossed(c0) && self.fx_on("flash") { self.flash = 1.7; }
                if t >= c0 && t < c0 + DASH { let k = ease_out((t - c0) / DASH); let u = &mut self.juice.actors[att];
                    u.x = home + (tx - home) * k; u.lean = 0.12 * k; u.stretch = 0.08; }
                for i in 0..hits {
                    let h0 = c0 + DASH + i as f32 * per;
                    if t >= h0 && t < h0 + WIND { let k = (t - h0) / WIND; let u = &mut self.juice.actors[att]; u.x = tx; u.stretch = 0.0; u.lean = 0.12 - 0.3 * k; }
                    if t >= h0 + WIND && t < h0 + WIND + STRIKE { let k = (t - h0 - WIND) / STRIKE; self.juice.actors[att].lean = -0.18 + 0.4 * k; }
                    if a.fired & (1 << i) == 0 && t >= h0 + WIND + STRIKE { a.fired |= 1 << i; self.impact(att, ult, i == hits - 1); }
                }
                if t >= r0 && t < r0 + BACK { let k = ease_out((t - r0) / BACK); let u = &mut self.juice.actors[att]; u.lean = 0.0; u.x = tx + (home - tx) * k; }
                if ult && t >= r0 + BACK { self.juice.actors[att].charged = 0.0; self.juice.dim = 0.45 * (1.0 - (t - r0 - BACK) / 0.3).max(0.0); }
                let fr = if t < c0 { if t < c0 * 0.4 { 1 } else { 2 } }
                    else if t < c0 + DASH { (((t - c0) / DASH) * 3.0).floor().min(2.0) as i32 }
                    else if t < r0 { let q = t - c0 - DASH; let tt = q - (q / per).floor() * per;
                        if tt < WIND { 3 } else if tt < WIND + STRIKE { 4 } else if tt < WIND + STRIKE + gap * 0.5 { 5 } else { 6 } }
                    else { 6 + (((t - r0) / BACK) * 3.0).floor().min(2.0) as i32 };
                self.juice.actors[att].atk = if t >= end { -1 } else { fr };
                if t >= end { let u = &mut self.juice.actors[att]; u.x = home; u.lean = 0.0; u.stretch = 0.0; u.charged = 0.0; self.juice.dim = 0.0; done = true; }
            }
            Kind::Death => {
                let w = a.who;
                if a.fired & 1 == 0 { a.fired |= 1; let u = &mut self.juice.actors[w]; u.flash = 1.0; u.shake_t = 0.2;
                    if self.fx_on("hitstop") { self.stop = 0.08; } if self.fx_on("shake") { self.shake = 0.7; } }
                if t >= 0.2 && t < 1.1 { self.juice.actors[w].dissolve = (t - 0.2) / 0.9; }
                if t >= 1.1 && t < 1.5 { self.juice.actors[w].dissolve = 1.0; }
                if a.fired & 2 == 0 && t >= 1.5 { a.fired |= 2; let u = &self.juice.actors[w]; let at = [u.x, u.home[1] - u.def.drawn_h * 0.5];
                    if self.fx_on("vfx") { self.burst(at, -std::f32::consts::FRAC_PI_2, true); } }
                if t >= 1.5 && t < 2.1 { self.juice.actors[w].dissolve = 1.0 - (t - 1.5) / 0.6; }
                if t >= 2.1 { let u = &mut self.juice.actors[w]; u.dissolve = 0.0; u.hp = 100; self.events.push(format!("heal,{},100", w)); done = true; }
            }
        }
        if !done { self.juice.act = Some(a); }
    }

    /// battle frame, route A; fills the vertex lists and draw calls
    pub(crate) fn battle_a(&mut self, dt: f32, wdt: f32, v: &mut Vec<Vtx>, ix: &mut Vec<u32>, draws: &mut Vec<Draw>) {
        self.step_act(wdt);
        for u in self.juice.actors.iter_mut() {
            u.time += wdt; u.flash = (u.flash - wdt * 5.0).max(0.0); u.shake_t = (u.shake_t - wdt).max(0.0); u.kb = (u.kb - wdt).max(0.0);
        }
        for c in self.juice.clips.iter_mut() { c.t += wdt; }
        let sheets = &self.juice.sheets; self.juice.clips.retain(|c| c.t * sheets[c.sheet].fps < sheets[c.sheet].n as f32);
        for n in self.juice.nums.iter_mut() { n.age += dt; } self.juice.nums.retain(|n| n.age < 0.9);
        self.juice.chroma = (self.juice.chroma - dt / 0.35 * 1.4).max(0.0);
        if self.juice.shock[3] > 0.0 { self.juice.shock_t += wdt; let k = ease_out(self.juice.shock_t / 0.6);
            self.juice.shock[2] = k * 520.0; if self.juice.shock_t >= 0.6 { self.juice.shock[3] = 0.0; } }
        // camera: push in while someone acts, shake on hits
        let acting = self.juice.act.as_ref().map(|a| a.kind != Kind::Death).unwrap_or(false);
        let want = if acting { 1.07 } else { 1.0 };
        self.zoom += (want - self.zoom) * (1.0 - (-dt * 5.0).exp());
        let sh = if self.fx_on("shake") { self.shake } else { 0.0 };
        let shake = [(self.t * 83.0).sin() * 10.0 * sh * sh, (self.t * 71.0).cos() * 8.0 * sh * sh];
        let (pa, pb) = (self.show.battle.a, self.show.battle.b);
        let focus = [(pa[0] + pb[0]) * 0.5, pa[1] - 150.0]; let zm = self.zoom;
        let cam = move |p: [f32; 2], par: f32| { let z = 1.0 + (zm - 1.0) * par;
            [(p[0] - focus[0]) * z + focus[0] + shake[0] * par, (p[1] - focus[1]) * z + focus[1] + shake[1] * par] };
        let full = [0.0, 0.0, 1.0, 1.0];
        // background + dim
        let bgs = self.texs[0].1; let s = (VIEW[0] / bgs[0]).max(VIEW[1] / bgs[1]) * 1.04;
        let c = cam([VIEW[0] * 0.5, VIEW[1] * 0.5 - 10.0], 0.45);
        Engine::quad(v, ix, c, bgs[0] * s * 0.5 * (1.0 + (zm - 1.0) * 0.45), bgs[1] * s * 0.5 * (1.0 + (zm - 1.0) * 0.45), 0.0, full, [1.0; 4]);
        cut(draws, ix, 0, false);
        if self.juice.dim > 0.0 { Engine::quad(v, ix, [VIEW[0] * 0.5, VIEW[1] * 0.5], VIEW[0], VIEW[1], 0.0, [0.5, 0.5, 0.5, 0.5], [0.0, 0.0, 0.0, self.juice.dim]); cut(draws, ix, 4, false); }
        let (fx_rim, fx_glow, fx_aura, fx_ring, fx_squash, fx_idle, fx_flash) =
            (self.fx_on("rim"), self.fx_on("glow"), self.fx_on("aura"), self.fx_on("ring"), self.fx_on("squash"), self.fx_on("idle"), self.fx_on("flash"));
        for ai in 0..self.juice.actors.len() {
            let jit_r = self.rng.f() - 0.5;
            let u = &self.juice.actors[ai];
            let fade = 1.0 - u.dissolve; let rim = u.def.rim; let dh = u.def.drawn_h;
            let kbx = if u.kb > 0.0 { -u.face * 10.0 * (u.kb / 0.12 * std::f32::consts::PI).sin() } else { 0.0 };
            let feet = [u.x + kbx, u.home[1]];
            // shadow
            Engine::quad(v, ix, cam([feet[0], feet[1] + 4.0], 1.0), dh * 0.3 * zm, 18.0 * zm, 0.0, full, [0.0, 0.0, 0.0, 0.55 * fade]);
            cut(draws, ix, 4, false);
            // ground ring: rotate, then squash to the ground plane
            if fx_ring { let r = dh * 0.36; let ang = u.time * 0.6; let (sn, cs) = ang.sin_cos();
                let cor: Vec<[f32; 2]> = [(-r, -r), (r, -r), (r, r), (-r, r)].iter()
                    .map(|&(x, y)| cam([feet[0] + cs * x - sn * y, feet[1] + (sn * x + cs * y) * 0.3], 1.0)).collect();
                let a = 0.55 * fade; quad4(v, ix, [cor[0], cor[1], cor[2], cor[3]], full, [rim[0] * a, rim[1] * a, rim[2] * a, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]);
                cut(draws, ix, self.juice.ring_tex, true); }
            // aura behind the body
            if fx_aura { let k = 1.0 + u.charged * 0.15; let (hw, hh) = (dh * 0.3 * k, dh * 0.58 * k);
                let a = (0.4 + (u.time * 2.0).sin() * 0.1 + u.charged * 0.15) * fade * 0.45;
                let cx = feet[0] + (u.def.w * 0.5 - u.def.feet[0]) * (dh / u.def.h);   // body centre, not the feet
                let top = feet[1] - hh * 2.0 * 0.9; let cor = [cam([cx - hw, top], 1.0), cam([cx + hw, top], 1.0), cam([cx + hw, top + hh * 2.0], 1.0), cam([cx - hw, top + hh * 2.0], 1.0)];
                quad4(v, ix, cor, full, [rim[0] * a, rim[1] * a, rim[2] * a, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]);
                cut(draws, ix, self.juice.aura_tex, true); }
            // body: squash and stretch, lean about the feet, idle breathing quantised to 6 fps
            // route B frames: the picked cell, its own feet point; the drawn frames already breathe and lean
            let (cw, chh, cfeet, uvr, tex, has_frames) = match &u.def.frames {
                Some(fs) if fs.idle[1] >= 1.0 => { let idx = if u.atk >= 0 && fs.attack[1] >= 1.0 { fs.attack[0] as i32 + u.atk.min(fs.attack[1] as i32 - 1) }
                                         else { fs.idle[0] as i32 + ((u.time * fs.idle[2]).floor() as i32).rem_euclid(fs.idle[1] as i32) };
                    let (col, row) = ((idx as u32 % fs.cols) as f32, (idx as u32 / fs.cols) as f32);
                    (fs.cell[0], fs.cell[1], fs.feet, [col * fs.cell[0] / fs.size[0], row * fs.cell[1] / fs.size[1], (col + 1.0) * fs.cell[0] / fs.size[0], (row + 1.0) * fs.cell[1] / fs.size[1]], fs.tex, true) }
                _ => (u.def.w, u.def.h, u.def.feet, full, u.tex, false) };
            let tq = (u.time * 6.0).floor() / 6.0;
            let breathe = if fx_idle && !has_frames { (tq * 2.2).sin() * 0.018 } else { 0.0 };
            let hit = if fx_squash { (u.shake_t * 0.6).min(0.12) } else { 0.0 };
            let a_ = 1.0 + breathe - hit - if fx_squash { u.stretch } else { 0.0 };
            let sc = dh / u.def.h; let (sx, sy) = (sc * (2.0 - a_), sc * a_);
            let jit = if u.shake_t > 0.0 { jit_r * 48.0 * u.shake_t } else { 0.0 };
            let (sn, cs) = (u.lean * u.face * if has_frames { 0.35 } else { 1.0 }).sin_cos();
            let body = |grow: f32| -> [[f32; 2]; 4] {
                // grow scales about the picture centre (glow copy); then lean about the feet
                let (cx, cy) = (cw * 0.5, chh * 0.5);
                let pts = [(0.0, 0.0), (cw, 0.0), (cw, chh), (0.0, chh)];
                let mut o = [[0.0f32; 2]; 4];
                for (k, &(px, py)) in pts.iter().enumerate() {
                    let (gx, gy) = ((px - cx) * grow + cx, (py - cy) * grow + cy);
                    let lx = (gx - cfeet[0]) * sx; let ly = (gy - cfeet[1]) * sy;
                    o[k] = cam([feet[0] + jit + cs * lx - sn * ly, feet[1] + sn * lx + cs * ly], 1.0);
                }
                o
            };
            let drawn_w = cw * sc * zm; let drawn_hh = chh * sc * zm;
            let light = [-u.face * 0.93, -0.37];
            let probe = [light[0] * 3.0 / drawn_w * (uvr[2] - uvr[0]), light[1] * 3.0 / drawn_hh * (uvr[3] - uvr[1])];
            let fl = if fx_flash { u.flash } else { 0.0 };
            let rim_s = if fx_rim { if u.charged > 0.0 { 1.6 } else { 0.85 } } else { 0.0 };
            quad4(v, ix, body(1.0), uvr, [1.0, 1.0, 1.0, 1.0], [fl, fl, fl, 0.0], [u.dissolve, probe[0], probe[1], 0.0], [rim[0], rim[1], rim[2], rim_s]);
            cut(draws, ix, tex, false);
            if fx_glow { let pw = if u.charged > 0.0 { 0.8 } else { 0.55 }; let a = pw * 0.4 * fade;
                quad4(v, ix, body(1.04), uvr, [rim[0] * a, rim[1] * a, rim[2] * a, a], [0.0; 4], [0.0, 0.0, 0.0, 3.5], [0.0; 4]);
                cut(draws, ix, tex, true); }
        }
        // frame clips (VFX sheets)
        for c in self.juice.clips.iter() {
            let sh = &self.juice.sheets[c.sheet]; let f = ((c.t * sh.fps) as u32).min(sh.n - 1);
            let (u0, v0) = ((f % sh.cols) as f32 * sh.cell / sh.size, (f / sh.cols) as f32 * sh.cell / sh.size); let du = sh.cell / sh.size;
            let hw = sh.cell * 0.5 * c.scale[0].abs(); let hh = sh.cell * 0.5 * c.scale[1];
            let (l, r) = if c.scale[0] < 0.0 { (u0 + du, u0) } else { (u0, u0 + du) };
            let p = cam(c.p, 1.0);
            let cor = [[p[0] - hw * zm, p[1] - hh * zm], [p[0] + hw * zm, p[1] - hh * zm], [p[0] + hw * zm, p[1] + hh * zm], [p[0] - hw * zm, p[1] + hh * zm]];
            quad4(v, ix, cor, [l, v0, r, v0 + du], [c.tint[0], c.tint[1], c.tint[2], 0.0], [0.0; 4], [0.0; 4], [0.0; 4]);
            cut(draws, ix, sh.tex, true);
        }
        // sparks and the flash ring (shared particle code)
        for add in [false, true] {
            for p in self.parts.iter().filter(|p| p.add == add) {
                let k = (p.age / p.life).clamp(0.0, 1.0);
                let c: Vec<f32> = (0..4).map(|i| p.c0[i] + (p.c1[i] - p.c0[i]) * k).collect();
                let sz = if p.size > 60.0 { p.size * (0.4 + k * 1.2) } else { p.size * (1.0 - 0.4 * k) };
                let sp = (p.v[0] * p.v[0] + p.v[1] * p.v[1]).sqrt(); let st = if add && p.size < 60.0 { (1.0 + sp / 300.0).min(4.0) } else { 1.0 };
                Engine::quad(v, ix, cam(p.p, 1.0), sz * st, sz, p.v[1].atan2(p.v[0]), full, [c[0] * c[3], c[1] * c[3], c[2] * c[3], if add { 0.0 } else { c[3] }]);
            }
            cut(draws, ix, 4, add);
        }
        // numbers: bitmap text, pop then rise and fade
        if let Some(font) = &self.juice.font {
            for n in self.juice.nums.iter() {
                let k = n.age / 0.9;
                let pop = if k < 0.15 { 1.8 - k / 0.15 * 0.8 } else { 1.0 };
                let a = if k > 0.6 { 1.0 - (k - 0.6) / 0.4 } else { 1.0 };
                let s = if n.big { 1.0 } else { 0.7 } * pop;
                let width: f32 = n.text.chars().filter_map(|ch| font.glyphs.get(&ch)).map(|g| g[4]).sum::<f32>() * s;
                let mut x = n.p[0] - width * 0.5; let y = n.p[1] - k * 60.0; let h = font.h * s;
                for ch in n.text.chars() { if let Some(g) = font.glyphs.get(&ch) {
                    let gw = g[4] * s; let cell = (g[2] - g[0]) * font.w * s; let x0 = x - (cell - gw) * 0.5;
                    let cor = [[x0, y - h * 0.5], [x0 + cell, y - h * 0.5], [x0 + cell, y + h * 0.5], [x0, y + h * 0.5]];
                    quad4(v, ix, cor, [g[0], g[1], g[2], g[3]], [n.color[0] * a, n.color[1] * a, n.color[2] * a, a], [0.0; 4], [0.0; 4], [0.0; 4]);
                    x += gw; } }
            }
            cut(draws, ix, font.tex, false);
        }
    }
}

pub fn quad4(v: &mut Vec<Vtx>, ix: &mut Vec<u32>, c: [[f32; 2]; 4], uv: [f32; 4], color: [f32; 4], add: [f32; 4], fx: [f32; 4], rim: [f32; 4]) {
    let b = v.len() as u32;
    for (k, (u, w)) in [(uv[0], uv[1]), (uv[2], uv[1]), (uv[2], uv[3]), (uv[0], uv[3])].iter().enumerate() {
        v.push(Vtx { pos: c[k], uv: [*u, *w], color, add, fx, rim });
    }
    ix.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
}

pub fn cut(draws: &mut Vec<Draw>, ix: &Vec<u32>, tex: usize, add: bool) {
    let n = ix.len() as u32; let i0 = draws.last().map(|d| d.i0 + d.n).unwrap_or(0);
    if n > i0 { draws.push(Draw { tex, add, i0, n: n - i0, k: 0 }); }
}
