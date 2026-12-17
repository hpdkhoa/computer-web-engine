// Space mode (mode 3) of our engine: the galaxy feeling of the Office galaxy theme (the owner, 2026-12-17: "upgrade our
// engine to have the same effect and feature to support at least this galaxy feeling"). Ported line by line from the
// approved preview's GLSL (cc/dashboard/frontend-design-preview/mission-control/mission-control-v6.html):
//   fs_space  : the starfield, the spiral galaxy disk and its bulge, and the black hole whose gravity bends light
//   fs_planet : a planet shaded on a true sphere, 11 world kinds, rings on the gas giant, an atmosphere rim
//   fs_star   : the centre of a star system: white or yellow star, pulsar, star nursery, supernova remnant, binary
//               stars, white dwarf in a ring nebula
// Coordinates: physical pixels, y down; a body's uv runs -1..1 with +y up (as in the GLSL).
struct G {
  view: vec4f, offset: vec4f, misc: vec4f, hexo: vec4f, grade: vec4f, shock: vec4f, post: vec4f, trail: array<vec4f, 32>,
  cam_c: vec4f, cam_f: vec4f, cam_r: vec4f, cam_u: vec4f,
  sp: vec4f,   // fov, black hole scale, galaxy turn, space on
};
@group(0) @binding(0) var<uniform> g: G;

// ---------- noise (same as the GLSL) ----------
fn h13(p0: vec3f) -> f32 { var p = fract(p0 * 0.1031); p += dot(p, p.zyx + 31.32); return fract((p.x + p.y) * p.z); }
fn h12(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn n2(p: vec2f) -> f32 { let i = floor(p); var f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(h12(i), h12(i + vec2f(1.0, 0.0)), f.x), mix(h12(i + vec2f(0.0, 1.0)), h12(i + vec2f(1.0, 1.0)), f.x), f.y); }
fn f2(p0: vec2f) -> f32 { var p = p0; var s = 0.0; var a = 0.5; for (var i = 0; i < 5; i++) { s += a * n2(p); p = p * 2.03 + vec2f(1.7, 9.2); a *= 0.5; } return s; }
fn n3(p: vec3f) -> f32 { let i = floor(p); var f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(h13(i), h13(i + vec3f(1.0, 0.0, 0.0)), f.x), mix(h13(i + vec3f(0.0, 1.0, 0.0)), h13(i + vec3f(1.0, 1.0, 0.0)), f.x), f.y),
             mix(mix(h13(i + vec3f(0.0, 0.0, 1.0)), h13(i + vec3f(1.0, 0.0, 1.0)), f.x), mix(h13(i + vec3f(0.0, 1.0, 1.0)), h13(i + vec3f(1.0, 1.0, 1.0)), f.x), f.y), f.z); }
fn f3(p0: vec3f) -> f32 { var p = p0; var s = 0.0; var a = 0.5; for (var i = 0; i < 6; i++) { s += a * n3(p); p = p * 2.02 + vec3f(1.3, 7.1, 4.7); a *= 0.5; } return s; }

// ---------- space: sky, galaxy disk, black hole ----------
fn sky(d: vec3f) -> vec3f {
  var c = vec3f(0.0);
  for (var l = 0; l < 2; l++) {
    let sc = select(380.0, 160.0, l == 0); let p = d * sc; let id = floor(p); let h = h13(id);
    let f = fract(p) - 0.5 - (vec3f(h13(id + 3.0), h13(id + 7.0), h13(id + 11.0)) - 0.5) * 0.6;
    let th = select(0.965, 0.985, l == 0);
    if (h > th) { let b = (h - th) / (1.0 - th);
      c += exp(-dot(f, f) * select(220.0, 110.0, l == 0)) * b * mix(vec3f(0.6, 0.72, 1.0), vec3f(1.0, 0.8, 0.6), h13(id + 5.0)) * select(1.3, 3.2, l == 0); }
  }
  let nb = f2(vec2f(atan2(d.z, d.x) * 2.5, d.y * 5.0));
  c += exp(-pow(dot(d, normalize(vec3f(0.35, 1.0, 0.25))), 2.0) * 10.0) * (nb * nb * vec3f(0.22, 0.1, 0.3) + vec3f(0.01, 0.015, 0.04));
  return c;
}
fn disk_em(p: vec3f, rdy: f32) -> vec3f {
  let ca = cos(g.sp.z); let sa = sin(g.sp.z);
  let x = vec2f(ca * p.x + sa * p.z, -sa * p.x + ca * p.z); let rr = length(x);
  let an = atan2(x.y, x.x); let ph = an - log(max(rr, 8.0) / 30.0) * 2.6;
  let arm = pow(0.5 + 0.5 * cos(2.0 * ph + f2(x * 0.02) * 1.6), 3.0);
  let n = f2(x * 0.035); let n2v = f2(x * 0.11 + 7.0);
  let fall = exp(-rr / 120.0) * smoothstep(300.0, 150.0, rr);
  let armc = mix(vec3f(0.35, 0.5, 1.0), vec3f(1.0, 0.45, 0.7), smoothstep(0.62, 0.8, n2v) * arm);
  let dust = smoothstep(0.45, 0.75, f2(x * 0.06 + vec2f(ph))) * (0.4 + 0.6 * arm);
  var e = (armc * (arm * 0.9 + 0.08) * (0.5 + n) + vec3f(1.0, 0.8, 0.55) * exp(-rr / 40.0) * 1.4) * fall * (1.0 - dust * 0.7);
  e += vec3f(1.0, 0.6, 0.8) * pow(n2v, 6.0) * arm * fall * 7.0;
  return e * min(6.0, 0.3 / abs(rdy)) * 0.75;
}
fn galaxy(ro: vec3f, rd: vec3f) -> vec3f {
  var c = vec3f(0.0);
  if (abs(rd.y) > 1e-4) { let t = -ro.y / rd.y; if (t > 0.0) { c += disk_em(ro + rd * t, rd.y); } }
  let tb = max(dot(-ro, rd), 0.0); let dm = length(ro + rd * tb);
  c += vec3f(1.0, 0.82, 0.6) * exp(-dm / 30.0) * 0.55;
  return c;
}
struct FO { @builtin(position) pos: vec4f };
@vertex fn vs_space(@builtin(vertex_index) vi: u32) -> FO {
  var p = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
  var o: FO; o.pos = vec4f(p[vi], 0.0, 1.0); return o;
}
@fragment fn fs_space(i: FO) -> @location(0) vec4f {
  let R = g.offset.zw; let T = g.misc.x; let BS = g.sp.y;
  let uv = vec2f(i.pos.x - 0.5 * R.x, 0.5 * R.y - i.pos.y) / R.y * 2.0;
  let C = g.cam_c.xyz; var rd = normalize(g.cam_f.xyz + (uv.x * g.cam_r.xyz + uv.y * g.cam_u.xyz) * g.sp.x);
  let rd0 = rd; let Cb = C / BS;
  var col = vec3f(0.0); var tr = 1.0;
  let b = dot(Cb, rd); let c0 = dot(Cb, Cb) - 400.0; let ds = b * b - c0;
  if (ds > 0.0 && -b - sqrt(ds) > 0.0) {
    var p = Cb + rd * (-b - sqrt(ds)); var v = rd; let cr = cross(p, v); let h2 = dot(cr, cr);
    for (var k = 0; k < 300; k++) {
      let r = length(p); if (r < 1.0) { tr = 0.0; break; }
      let dt = clamp(0.075 * r, 0.015, 0.7); let pp = p; v += -1.5 * h2 * p / pow(r, 5.0) * dt; p += v * dt;
      if (pp.y * p.y < 0.0) {
        let q = mix(pp, p, pp.y / (pp.y - p.y)); let rr = length(q.xz);
        if (rr > 2.3 && rr < 10.0) {
          let a = T * pow(rr, -1.5) * 1.6; let qq = mat2x2f(cos(a), -sin(a), sin(a), cos(a)) * q.xz;
          let n = f2(qq * 1.4) * 0.55 + f2(vec2f(rr * 4.0, rr * 0.5) + qq * 0.35) * 0.45; let st = 0.75 + 0.25 * sin(rr * 7.0 + n * 9.0 + f2(qq * 3.0) * 4.0);
          let dens = smoothstep(2.3, 2.9, rr) * smoothstep(10.0, 5.0, rr) * (0.25 + 1.1 * n * st); let tp = pow(2.3 / rr, 0.85);
          let base = mix(vec3f(0.9, 0.25, 0.05), vec3f(1.0, 0.8, 0.5), smoothstep(0.3, 0.8, tp)) + vec3f(0.5, 0.5, 0.55) * pow(tp, 3.0);
          let ov = normalize(vec3f(-q.z, 0.0, q.x)) * sqrt(0.5 / rr); let gg = 1.0 + dot(ov, -normalize(v)) * 1.35;
          col += tr * base * dens * pow(max(gg, 0.15), 3.0) * 4.2 * tp * tp; tr *= 1.0 - clamp(dens * 0.8, 0.0, 1.0);
        }
      }
      if (r > 20.5 && dot(p, v) > 0.0) { break; } if (tr < 0.01) { break; }
    }
    rd = normalize(v);
  }
  col += tr * (sky(rd) + galaxy(C, rd0));
  col = 1.0 - exp(-col * 1.5);
  return vec4f(pow(col, vec3f(0.92)), 1.0);
}

// ---------- bodies: a quad per planet or star ----------
struct BO { @builtin(position) pos: vec4f, @location(0) q: vec2f, @location(1) l: vec4f, @location(2) k: vec4f, @location(3) ax: vec4f };
// vertex: pos (px), uv (-1..1, +y up), color = light xyz + glow, add = kind, seed, fade, Q (quad size / radius), fx = axis x y z, -
@vertex fn vs_body(@location(0) p: vec2f, @location(1) uv: vec2f, @location(2) color: vec4f, @location(3) add: vec4f,
  @location(4) fx: vec4f, @location(5) rim: vec4f) -> BO {
  var o: BO; let ndc = p / g.offset.zw * 2.0 - 1.0; o.pos = vec4f(ndc.x, -ndc.y, 0.0, 1.0);
  o.q = uv; o.l = color; o.k = add; o.ax = fx; return o;
}
fn ry(a: f32) -> mat3x3f { let c = cos(a); let s = sin(a); return mat3x3f(c, 0.0, -s, 0.0, 1.0, 0.0, s, 0.0, c); }
fn rx(a: f32) -> mat3x3f { let c = cos(a); let s = sin(a); return mat3x3f(1.0, 0.0, 0.0, 0.0, c, s, 0.0, -s, c); }
fn atm(K: f32) -> vec3f {
  if (K < 0.5) { return vec3f(0.6, 0.82, 1.0); } if (K < 1.5) { return vec3f(1.0, 0.45, 0.18); } if (K < 2.5) { return vec3f(0.35, 0.68, 1.0); }
  if (K < 3.5) { return vec3f(1.0, 0.82, 0.55); } if (K < 4.5) { return vec3f(1.0, 0.8, 0.35); } if (K < 5.5) { return vec3f(0.45, 0.5, 0.58); }
  if (K < 6.5) { return vec3f(1.0, 0.75, 0.45); } if (K < 7.5) { return vec3f(0.5, 1.0, 0.6); } if (K < 8.5) { return vec3f(0.4, 0.7, 1.0); }
  if (K < 9.5) { return vec3f(0.7, 1.0, 0.2); } return vec3f(1.0, 0.55, 0.35);
}
fn ring(u: vec2f, L: vec3f, SEED: f32) -> vec4f {
  let ta = 0.38; let z = -u.y * cos(ta) / sin(ta); let rr = length(vec3f(u, z));
  if (rr < 1.35 || rr > 2.15) { return vec4f(0.0); }
  let n = f2(vec2f(rr * 26.0, SEED)); let b = 0.45 + 0.55 * sin(rr * 38.0 + n * 5.0);
  let a = smoothstep(1.35, 1.42, rr) * smoothstep(2.15, 2.05, rr) * (0.35 + 0.6 * b) * select(1.0, 0.15, rr > 1.7 && rr < 1.76);
  let lit = 0.35 + 0.65 * max(dot(normalize(vec3f(u, z)), L) * 0.5 + 0.5, 0.0);
  let c = mix(vec3f(0.75, 0.62, 0.45), vec3f(0.95, 0.9, 0.8), n) * lit;
  return vec4f(c * a, a) * select(-1.0, 1.0, z > 0.0);
}
@fragment fn fs_planet(i: BO) -> @location(0) vec4f {
  let L = i.l.xyz; let GLOW = i.l.w; let K = i.k.x; let SEED = i.k.y; let FADE = i.k.z; let Q = i.k.w; let T = g.misc.x;
  let u = i.q * Q; let r2 = dot(u, u); var o = vec4f(0.0); let at = atm(K);
  var rg = vec4f(0.0); if (K > 2.5 && K < 3.5) { rg = ring(u, L, SEED); }
  if (rg.a < 0.0 && r2 > 1.0) { o = -rg; }
  if (r2 < 1.0) {
    let n = vec3f(u, sqrt(1.0 - r2)); let pn = rx(0.35) * ry(T * 0.05 + SEED) * n; let sp = pn * 2.0 + SEED * 3.7;
    let d = max(dot(n, L), 0.0); let w = dot(n, L) * 0.5 + 0.5; var al = vec3f(0.0); var em = vec3f(0.0); var spec = 0.0;
    if (K < 0.5) { let f = f3(sp * 1.6); let cr = f3(sp * 5.0); al = mix(vec3f(0.42, 0.5, 0.62), vec3f(0.9, 0.95, 1.0), smoothstep(0.38, 0.68, f)); al *= 0.75 + 0.5 * abs(cr - 0.5) * 2.0;
      al = mix(al, vec3f(0.2, 0.3, 0.45), smoothstep(0.55, 0.6, f3(sp * 9.0)) * 0.35); spec = smoothstep(0.6, 0.7, f) * 0.4; }
    else if (K < 1.5) { let f = f3(sp * 2.2); let c = abs(f3(sp * 3.2 + 3.0) - 0.5); al = mix(vec3f(0.05, 0.035, 0.03), vec3f(0.26, 0.17, 0.13), f) * (0.7 + 0.6 * f3(sp * 7.0));
      let k = smoothstep(0.035, 0.0, c) * smoothstep(0.35, 0.6, f3(sp * 1.1 + 5.0)); em = vec3f(1.0, 0.32, 0.04) * k * 1.7 + vec3f(1.0, 0.7, 0.3) * pow(k, 6.0) * 1.5; em *= 0.7 + 0.3 * sin(T * 1.5 + f * 20.0); }
    else if (K < 2.5) { let f = f3(sp * 1.8); let ld = smoothstep(0.5, 0.53, f);
      al = mix(mix(vec3f(0.01, 0.06, 0.2), vec3f(0.03, 0.18, 0.38), smoothstep(0.3, 0.5, f)), mix(vec3f(0.13, 0.36, 0.12), vec3f(0.55, 0.45, 0.3), smoothstep(0.58, 0.72, f)), ld);
      al = mix(al, vec3f(0.95), smoothstep(0.85, 0.95, abs(pn.y))); let cl = smoothstep(0.5, 0.78, f3(ry(T * 0.02) * sp * 1.4 + 9.0)); al = mix(al, vec3f(0.96), cl); spec = (1.0 - ld) * (1.0 - cl); }
    else if (K < 3.5) { let w2 = f3(vec3f(sp.x * 0.6, sp.y * 5.0, sp.z * 0.6)); let bd = sin(pn.y * 15.0 + w2 * 6.0);
      al = mix(vec3f(0.72, 0.5, 0.32), vec3f(0.96, 0.88, 0.74), bd * 0.5 + 0.5); al = mix(al, vec3f(0.62, 0.28, 0.18), smoothstep(0.62, 0.8, f3(sp * 2.6 + ry(T * 0.03) * vec3f(1.0))) * 0.5); }
    else if (K < 4.5) { let fc = h13(floor(sp * 3.0)); let f = f3(sp * 2.0);
      al = mix(vec3f(0.45, 0.32, 0.1), vec3f(1.0, 0.84, 0.42), 0.35 + 0.65 * fc) * (0.7 + 0.5 * f); em = vec3f(1.0, 0.8, 0.4) * pow(f3(sp * 11.0), 7.0) * 3.0 * (0.6 + 0.4 * sin(T * 2.0 + fc * 9.0)); spec = 0.8; }
    else if (K < 5.5) { let f = f3(sp * 1.4); let c1 = f3(sp * 4.5 + 2.0); let c2 = f3(sp * 9.0 + 7.0); al = vec3f(0.36, 0.35, 0.34) * (0.65 + 0.55 * f);
      al *= 1.0 - 0.45 * smoothstep(0.58, 0.62, c1) + 0.25 * smoothstep(0.52, 0.58, c1) * (1.0 - smoothstep(0.58, 0.62, c1)); al *= 0.85 + 0.3 * c2; }
    else if (K < 6.5) { let f = f3(sp * 1.3); let du = sin(dot(sp, vec3f(9.0, 2.0, 5.0)) + f * 12.0) * 0.5 + 0.5;
      al = mix(vec3f(0.6, 0.38, 0.18), vec3f(0.95, 0.78, 0.5), f) * (0.8 + 0.22 * du); al = mix(al, vec3f(0.4, 0.22, 0.12), smoothstep(0.62, 0.7, f3(sp * 3.0 + 4.0)) * 0.6); spec = 0.05; }
    else if (K < 7.5) { let f = f3(sp * 1.7); let ld = smoothstep(0.44, 0.48, f);
      al = mix(mix(vec3f(0.01, 0.08, 0.09), vec3f(0.02, 0.2, 0.2), f), mix(vec3f(0.03, 0.24, 0.06), vec3f(0.22, 0.42, 0.08), f3(sp * 6.0)), ld);
      let cl = smoothstep(0.45, 0.8, f3(ry(T * 0.025) * sp * 2.2 + 3.0)); al = mix(al, vec3f(0.92, 0.96, 0.94), cl * 0.85); spec = (1.0 - ld) * (1.0 - cl) * 0.8; }
    else if (K < 8.5) { let w2 = f3(vec3f(sp.x * 0.5, sp.y * 6.0, sp.z * 0.5)); let bd = sin(pn.y * 11.0 + w2 * 5.0);
      al = mix(vec3f(0.1, 0.28, 0.62), vec3f(0.55, 0.82, 0.96), bd * 0.5 + 0.5); let sc = vec2f(atan2(pn.z, pn.x) - 1.0, pn.y + 0.3); let sd = length(sc * vec2f(1.0, 2.2));
      al = mix(al, vec3f(0.04, 0.1, 0.3), smoothstep(0.3, 0.18, sd) * 0.9); al = mix(al, vec3f(0.9, 0.97, 1.0), smoothstep(0.22, 0.18, abs(sd - 0.25)) * 0.4); spec = 0.15; }
    else if (K < 9.5) { let f = f3(sp * 2.1); let gg = f3(sp * 4.0 + vec3f(0.0, T * 0.08, 0.0));
      al = mix(vec3f(0.15, 0.2, 0.02), vec3f(0.62, 0.78, 0.12), f); em = vec3f(0.45, 1.0, 0.15) * smoothstep(0.6, 0.72, gg) * 0.55 * (0.7 + 0.3 * sin(T * 2.0 + f * 15.0)); spec = 0.3; }
    else { let f = f3(sp * 1.6); let cn = abs(f3(sp * 3.0 + 8.0) - 0.5); al = mix(vec3f(0.3, 0.1, 0.05), vec3f(0.78, 0.4, 0.2), f);
      al *= 0.55 + 0.45 * smoothstep(0.0, 0.06, cn); al = mix(al, vec3f(0.45, 0.43, 0.42), smoothstep(0.55, 0.68, f3(sp * 2.5 + 1.0)) * 0.7);
      al = mix(al, vec3f(0.95), smoothstep(0.9, 0.97, abs(pn.y))); }
    let d2 = max(dot(n, normalize(vec3f(-0.45, 0.55, 0.7))), 0.0);
    var c = al * (d * 1.1 * vec3f(1.0, 0.9, 0.78) + d2 * 0.55 * vec3f(0.75, 0.85, 1.0) + 0.03) + em;
    let hv = normalize(L + vec3f(0.0, 0.0, 1.0)); c += spec * pow(max(dot(n, hv), 0.0), 48.0) * vec3f(1.0, 0.9, 0.8) * 0.9;
    let rim = pow(1.0 - n.z, 2.5); c += at * rim * (0.15 + w * 1.1) * (0.55 + GLOW);
    c += vec3f(0.9, 0.5, 0.25) * pow(max(dot(n, L), 0.0), 2.0) * 0.05;
    let a = smoothstep(1.0, 0.97, sqrt(r2)); o = vec4f(c * a, a) + o * (1.0 - a);
  } else {
    let r = sqrt(r2); let nn = normalize(vec3f(u, 0.0)); let w = max(dot(nn, L) * 0.6 + 0.4, 0.0);
    let h = exp(-(r - 1.0) * 12.0) * (0.25 + 0.9 * GLOW) * w; o += vec4f(at * h, h * 0.6);
  }
  if (rg.a > 0.0) { o = rg + o * (1.0 - rg.a); }
  return o * FADE;
}

fn pt(u: vec2f, s: f32) -> vec3f { let r2 = dot(u, u); return vec3f(exp(-r2 / (s * s)) * 2.0 + s * s * 0.6 / (r2 + s * s * 0.6)); }
fn spikes(u: vec2f, k: f32, w: f32) -> vec3f { let v = mat2x2f(0.7071, -0.7071, 0.7071, 0.7071) * u;
  return vec3f((exp(-abs(u.y) * k) * exp(-abs(u.x) * w) + exp(-abs(u.x) * k) * exp(-abs(u.y) * w)) + 0.35 * (exp(-abs(v.y) * k * 1.4) * exp(-abs(v.x) * w * 2.0) + exp(-abs(v.x) * k * 1.4) * exp(-abs(v.y) * w * 2.0))); }
@fragment fn fs_star(i: BO) -> @location(0) vec4f {
  let u = i.q; let r = length(u); let a = atan2(u.y, u.x); let TY = i.k.x; let SEED = i.k.y; let FADE = i.k.z; let T = g.misc.x;
  let AX = i.ax.xy; let AXZ = i.ax.z;
  var c = vec3f(0.0); var al = 0.0;
  if (TY < 0.5 || (TY > 5.5 && TY < 6.5)) {
    let br = 0.17; let body = smoothstep(br, br - 0.01, r);
    let tint = select(vec3f(1.0, 0.8, 0.48), vec3f(0.82, 0.9, 1.0), TY < 0.5);
    let gr = f2(u * 38.0 + vec2f(T * 0.2, -T * 0.15)) * 0.6 + f2(u * 90.0 - T * 0.3) * 0.4; let bc = tint * (1.25 + 0.55 * gr) * (1.0 - 0.35 * smoothstep(0.0, br, r));
    let cor = pow(f2(vec2f(a * 4.0 + SEED, r * 5.0 - T * 0.35)), 2.0) * exp(-(r - br) * 6.0) * step(br - 0.01, r) * 1.8;
    let halo = 0.022 / (r + 0.02) * smoothstep(1.0, 0.15, r);
    c = bc * body + tint * (cor + halo) * (1.0 - body) + tint * spikes(u, 150.0, 2.4) * 0.8 * (1.0 - body) + tint * exp(-r * r * 14.0) * 0.25; al = body;
  } else if (TY < 1.5) {
    let t = dot(u, AX); let d = abs(u.x * AX.y - u.y * AX.x); let Lb = length(AX) + 0.001;
    let w = 0.006 + abs(t) * 0.05; let beam = exp(-d * d / (w * w)) * exp(-abs(t) / (0.45 * Lb + 0.05)) * smoothstep(0.0, 0.05, abs(t));
    let flash = pow(abs(AXZ), 12.0); let bcol = vec3f(0.55, 0.75, 1.0);
    let neb = pow(f2(u * 4.0 + vec2f(T * 0.05, 0.0)), 2.0) * smoothstep(0.75, 0.1, r) * 1.1;
    let rg = exp(-pow((length(u * vec2f(1.0, 2.6)) - 0.18) * 22.0, 2.0)) * 0.7;
    c = bcol * beam * 2.2 + pt(u, 0.025) * vec3f(0.8, 0.9, 1.0) * (1.0 + flash * 6.0) + vec3f(0.45, 0.3, 1.0) * neb + vec3f(0.6, 0.7, 1.0) * rg * (0.5 + 0.5 * sin(T * 6.0)) + bcol * flash * exp(-r * r * 6.0) * 1.4;
  } else if (TY < 2.5) {
    let w = u * 1.6 + vec2f(f2(u * 2.3 + T * 0.008 + SEED), f2(u * 2.3 + 5.0 + SEED)) * 1.3; let f = f2(w); let gg = f2(w * 1.9 + 3.0);
    let dens = pow(f, 1.6) * smoothstep(1.0, 0.15, r) * 2.6; var col = mix(vec3f(1.0, 0.28, 0.5), vec3f(0.2, 0.85, 0.85), smoothstep(0.35, 0.7, gg)); col = mix(col, vec3f(1.0, 0.7, 0.35), smoothstep(0.7, 0.9, f) * 0.6);
    let dust = smoothstep(0.5, 0.72, f2(u * 4.0 + 9.0 + SEED)) * smoothstep(1.0, 0.3, r);
    c = col * dens * (1.0 - dust * 0.85); al = dust * 0.75;
    for (var k = 0; k < 7; k++) { let spp = vec2f(h12(vec2f(f32(k), SEED)) - 0.5, h12(vec2f(SEED, f32(k) + 4.0)) - 0.5) * 1.1; c += pt(u - spp, 0.008) * vec3f(0.8, 0.9, 1.0) * 0.7; }
    c += pt(u, 0.02) * vec3f(0.75, 0.88, 1.0) * 1.3 + vec3f(0.8, 0.9, 1.0) * spikes(u, 260.0, 5.0) * 0.5;
  } else if (TY < 3.5) {
    let R0 = 0.52 + 0.015 * sin(T * 0.2); let wob = f2(vec2f(a * 2.0 + SEED, 1.0)) * 0.16;
    let rn = 1.0 - abs(f2(vec2f(a * 5.0 + SEED, r * 9.0)) * 2.0 - 1.0); let fil = pow(rn, 5.0) * exp(-pow((r - R0 - wob) * 5.5, 2.0));
    let col = mix(vec3f(1.0, 0.38, 0.18), vec3f(0.35, 0.95, 0.75), smoothstep(0.3, 0.7, f2(vec2f(a * 1.5, r * 3.0) + SEED)));
    let shell = exp(-pow((r - R0 - wob) * 4.0, 2.0)) * 0.25;
    c = col * (fil * 2.4 + shell) + vec3f(0.35, 0.55, 1.0) * exp(-r * r * 22.0) * 0.9 * (0.6 + 0.4 * f2(u * 12.0 + T * 0.3)) + pt(u, 0.012) * vec3f(0.8, 0.9, 1.0); al = fil * 0.2;
  } else if (TY < 4.5) {
    let an = T * 0.7; let p1 = vec2f(cos(an), sin(an) * 0.45) * 0.2; let p2 = -p1 * 1.5;
    let d1 = u - p1; let dk = exp(-pow((length(d1 * vec2f(1.0, 2.4)) - 0.12) * 26.0, 2.0)) * (0.6 + 0.6 * f2(vec2f(atan2(d1.y, d1.x) * 3.0 - T * 2.0, 1.0)));
    var st = 0.0; for (var k = 0; k < 18; k++) { let kk = f32(k) / 17.0; let pp = mix(p2, p1, kk) + vec2f(-p1.y, p1.x) * sin(kk * 3.14) * 0.9 * (1.0 - kk); st += exp(-dot(u - pp, u - pp) / (0.0009 + kk * 0.0006)) * (1.0 - kk * 0.4); }
    c = pt(u - p1, 0.05) * vec3f(0.6, 0.75, 1.0) * 1.2 + pt(u - p2, 0.07) * vec3f(1.0, 0.62, 0.3) * 1.1 + vec3f(1.0, 0.55, 0.35) * st * 0.45 + vec3f(1.0, 0.8, 0.6) * dk * 1.4 + vec3f(0.7, 0.75, 1.0) * spikes(u - p1, 220.0, 5.0) * 0.4;
    al = smoothstep(0.07, 0.065, length(u - p2)) * 0.8;
  } else if (TY < 5.5) {
    let e = length(u * vec2f(1.0, 1.35)); let an2 = atan2(u.y * 1.35, u.x); let tx = f2(vec2f(an2 * 6.0 + SEED, e * 10.0));
    let rg = exp(-pow((e - 0.45) * 6.0, 2.0)) * (0.55 + 0.7 * tx); let col = mix(vec3f(0.3, 0.8, 1.0), vec3f(1.0, 0.35, 0.3), smoothstep(0.35, 0.62, e));
    c = col * rg * 1.1 + vec3f(0.3, 0.7, 1.0) * exp(-e * e * 12.0) * 0.35 + vec3f(1.0, 0.4, 0.35) * exp(-pow((e - 0.75) * 4.0, 2.0)) * 0.18 * tx + pt(u, 0.012) * vec3f(0.9, 0.95, 1.0) * 1.2; al = rg * 0.15;
  }
  let edge = smoothstep(1.0, 0.85, r);
  return vec4f(c * edge * FADE, al * edge * FADE);
}
