struct G {
  view: vec4f,     // logical w, h, scale, mode (0 battle, 1 map)
  offset: vec4f,   // physical offset x, y, canvas w, h
  misc: vec4f,     // time, flash, sight radius, trail count
  hexo: vec4f,     // hex origin x, y, R, grid alpha
  grade: vec4f,    // warm, contrast, vignette, saturation
  shock: vec4f,    // shockwave centre x, y (view px), radius, strength
  post: vec4f,     // chroma, bloom, -, -
  trail: array<vec4f, 32>,
};
@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

fn to_clip(p: vec2f) -> vec4f {
  let phys = p * g.view.z + g.offset.xy;
  let ndc = phys / g.offset.zw * 2.0 - 1.0;
  return vec4f(ndc.x, -ndc.y, 0.0, 1.0);
}

struct VO { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) color: vec4f, @location(2) add: vec4f,
  @location(3) fx: vec4f, @location(4) rim: vec4f };

@vertex fn vs_sprite(@location(0) p: vec2f, @location(1) uv: vec2f, @location(2) color: vec4f, @location(3) add: vec4f,
  @location(4) fx: vec4f, @location(5) rim: vec4f) -> VO {
  var o: VO; o.pos = to_clip(p); o.uv = uv; o.color = color; o.add = add; o.fx = fx; o.rim = rim; return o;
}

// textures hold premultiplied alpha; color multiplies, add brightens (hit flash) inside the shape only.
// fx.x dissolve with a burning edge; fx.yz rim probe offset: the edge that faces the light glows in rim.rgb * rim.w;
// fx.w > 0 samples a blurred mip (glow copy)
@fragment fn fs_sprite(i: VO) -> @location(0) vec4f {
  let t0 = textureSample(tex, samp, i.uv);
  let tb = textureSampleLevel(tex, samp, i.uv, i.fx.w);
  let probe = textureSample(tex, samp, i.uv + i.fx.yz).a;
  let t = select(t0, tb, i.fx.w > 0.0);
  let c = t * i.color;
  var rgb = c.rgb + i.add.rgb * c.a;
  var a = c.a;
  let edge = a * (1.0 - probe);
  rgb += i.rim.rgb * edge * i.rim.w * (0.75 + 0.25 * sin(g.misc.x * 3.0));
  if (i.fx.x > 0.0) {
    let dims = vec2f(textureDimensions(tex));
    let n = hash(floor(i.uv * dims / 6.0));
    let keep = step(i.fx.x, n);
    let burn = (1.0 - step(i.fx.x + 0.08, n)) * keep;
    rgb = mix(rgb, vec3f(1.0, 0.45, 0.1) * a, burn);
    rgb *= keep; a *= keep;
  }
  return vec4f(rgb, a);
}

// post pass: grade, vignette, hit flash; on the map: fog of war from the walked trail and a faint hex grid
@group(0) @binding(1) var tscene: texture_2d<f32>;
@group(0) @binding(3) var tglow: texture_2d<f32>;
struct FO { @builtin(position) pos: vec4f };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> FO {
  var p = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
  var o: FO; o.pos = vec4f(p[vi], 0.0, 1.0); return o;
}
fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn vnoise(p: vec2f) -> f32 {
  let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x), u.y);
}
fn fbm(p0: vec2f) -> f32 { var p = p0; var v = 0.0; var a = 0.5; for (var i = 0; i < 4; i++) { v += a * vnoise(p); p *= 2.03; a *= 0.5; } return v; }
fn hex_dist(p: vec2f) -> f32 {
  // distance to the nearest hex edge (flat-top), in px
  let R = g.hexo.z; let l = p - g.hexo.xy;
  let q = (2.0 / 3.0 * l.x) / R; let r = (-1.0 / 3.0 * l.x + sqrt(3.0) / 3.0 * l.y) / R; let s = -q - r;
  var rq = round(q); var rr = round(r); let rs = round(s);
  let dq = abs(rq - q); let dr = abs(rr - r); let ds = abs(rs - s);
  if (dq > dr && dq > ds) { rq = -rr - rs; } else if (dr > ds) { rr = -rq - rs; }
  let c = g.hexo.xy + vec2f(1.5 * R * rq, sqrt(3.0) * R * (rr + rq * 0.5));
  let d = abs(p - c);
  let h = max(d.y, d.x * 0.866 + d.y * 0.5);   // flat-top hex: inradius distance
  return R * 0.866 - h;
}
@fragment fn fs_post(i: FO) -> @location(0) vec4f {
  let p = (i.pos.xy - g.offset.xy) / g.view.z;
  // shockwave: push the picture outward along a ring that grows
  var pp = p;
  if (g.shock.w > 0.0) {
    let d = p - g.shock.xy; let r = length(d);
    let k = 1.0 - clamp(abs(r - g.shock.z) / 26.0, 0.0, 1.0);
    pp -= normalize(d + vec2f(0.0001)) * k * k * g.shock.w;
  }
  let suv = (pp * g.view.z + g.offset.xy) / g.offset.zw;
  var c = textureSampleLevel(tscene, samp, suv, 0.0).rgb;
  // chroma: red and blue split toward the screen edge
  if (g.post.x > 0.0) {
    let o = (pp / g.view.xy - 0.5) * g.post.x * 10.0 * g.view.z / g.offset.zw;
    c.r = textureSampleLevel(tscene, samp, suv + o, 0.0).r;
    c.b = textureSampleLevel(tscene, samp, suv - o, 0.0).b;
  }
  let t = g.misc.x;
  if (g.view.w > 0.5) {
    var seen = 0.0; var sight = 0.0;
    let n = i32(g.misc.w);
    for (var k = 0; k < 32; k++) {
      if (k >= n) { break; }
      let tp = g.trail[k];
      let d = distance(p, tp.xy);
      seen = max(seen, 1.0 - smoothstep(tp.z * 0.75, tp.z, d));
      if (tp.w > 0.5) { sight = max(sight, 1.0 - smoothstep(g.misc.z * 0.7, g.misc.z, d)); }
    }
    let nz = fbm(p / 90.0 + vec2f(t * 0.05, t * 0.02));
    seen = clamp(seen + (nz - 0.5) * 0.35, 0.0, 1.0);
    sight = clamp(sight + (nz - 0.5) * 0.25, 0.0, 1.0);
    let grey = dot(c, vec3f(0.3, 0.59, 0.11));
    let remembered = mix(vec3f(grey), c, 0.45) * 0.72;
    let fogc = vec3f(0.07, 0.075, 0.09) + nz * vec3f(0.08, 0.075, 0.07);
    var m = mix(fogc, remembered, seen);
    m = mix(m, c, sight);
    // faint hex grid where the party can see
    let e = hex_dist(p);
    let line = (1.0 - smoothstep(0.0, 1.6, e)) * g.hexo.w * sight;
    c = mix(m, vec3f(1.0, 0.93, 0.78), line);
  }
  // grade: warm tint, contrast, saturation, vignette, flash
  c = c * vec3f(1.0 + g.grade.x, 1.0, 1.0 - g.grade.x);
  c = (c - 0.5) * (1.0 + g.grade.y) + 0.5;
  let l = dot(c, vec3f(0.3, 0.59, 0.11));
  c = mix(vec3f(l), c, g.grade.w);
  // bloom: blur of the glow layer only (effects and glow copies), so the sky stays clean
  if (g.post.y > 0.0) {
    var b = vec3f(0.0);
    for (var k = 0; k < 12; k++) {
      let an = f32(k) * 0.5236;
      for (var j = 1; j <= 3; j++) {
        let o = vec2f(cos(an), sin(an)) * f32(j) * 7.0 * g.view.z / g.offset.zw;
        b += textureSampleLevel(tglow, samp, suv + o, 0.0).rgb;
      }
    }
    c += b / 36.0 * g.post.y * 1.6;
  }
  let uv = p / g.view.xy - 0.5;
  c *= 1.0 - g.grade.z * smoothstep(0.35, 0.85, length(uv * vec2f(1.0, 0.8)));
  c = mix(c, vec3f(1.0, 0.97, 0.9), g.misc.y);
  // letterbox outside the logical view
  let inside = step(0.0, p.x) * step(0.0, p.y) * step(p.x, g.view.x) * step(p.y, g.view.y);
  return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)) * inside, 1.0);
}
