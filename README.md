# computer-web-engine

![status](https://img.shields.io/badge/status-machine%20use%20only-red)
![lang](https://img.shields.io/badge/Rust-wgpu-orange)
![target](https://img.shields.io/badge/target-wasm32-blue)
![gpu](https://img.shields.io/badge/GPU-WebGPU%20%2B%20WebGL2-green)

> **Machine use only until the results are out.**
> Agents and scripts drive this engine. It is not a ready engine for people to use yet.
> The owner's words: "the purpose of this engine is using for machine only til result is out".

## What it is

| Part | What it does |
|---|---|
| Core | Rust + wgpu, built to WebAssembly; runs on WebGPU and falls back to WebGL2 |
| Mode 0 | Battle: one painted picture per unit, bent by an auto rig; hit stop, shake, sparks, glow, bloom |
| Mode 1 | Map: painted map, party walk, fog of war, hex grid |
| Mode 2 | Sprites: a scene list from code (`set_sprites`), live texture swap (`update_texture`, `free_texture`) |
| Mode 3 | Space: ray-marched black hole, galaxy, planets and stars (`set_space`, `set_bodies`, `space.wgsl`) |

## Files

| Path | Content |
|---|---|
| `src/lib.rs` | Engine, modes, the JS API |
| `src/juice.rs` | Battle effects |
| `src/poc.wgsl` | Sprite, map and post shaders |
| `src/space.wgsl` | Space mode shader |
| `pkg/` | Built wasm and JS glue, ready to import |

## Build

```sh
cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir pkg --out-name pocengine \
  target/wasm32-unknown-unknown/release/pocengine.wasm
```

## Use

```js
import init, { start } from "./pkg/pocengine.js";
await init();
const eng = await start(canvas, rigsJson, animsJson, showJson);
eng.set_mode(3);
requestAnimationFrame(function loop(t) {
  eng.frame(t, canvas.width, canvas.height);
  requestAnimationFrame(loop);
});
```
