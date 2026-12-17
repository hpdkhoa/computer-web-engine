/* tslint:disable */
/* eslint-disable */

export class Engine {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * queue an action: kind attack | ult | death, who 0 survivor, 1 ghoul
     */
    act(kind: string, who: number): void;
    /**
     * bitmap font: atlas texture index + {"h": px, "glyphs": {"0": [u0, v0, u1, v1, advance px], ...}}
     */
    add_font(tex: number, json: string): void;
    /**
     * add an RGBA texture (straight alpha); premultiplied and mip-mapped here
     */
    add_texture(w: number, h: number, data: Uint8Array | number[]): number;
    /**
     * asset loader: a texture with a name (the file name); returns its index
     */
    add_texture_named(name: string, w: number, h: number, data: Uint8Array | number[]): number;
    backend(): string;
    battle_ready(): boolean;
    events(): string;
    frame(now_ms: number, w: number, h: number): void;
    /**
     * free a texture's GPU memory; its index stays and draws nothing (a 1 x 1 clear texel)
     */
    free_texture(id: number): void;
    fx_names(): string;
    set_auto(on: boolean): void;
    /**
     * space mode bodies, 16 floats each, drawn in the order given (far first), in canvas pixels: type (0 planet, 1 star),
     * kind (planet 0..10, star 0 white, 1 pulsar, 2 nursery, 3 remnant, 4 binary, 5 white dwarf, 6 yellow), centre x, y,
     * half size, Q (half size / radius, planets), light xyz (view space), glow, fade, seed, beam axis xyz (pulsar), -
     */
    set_bodies(data: Float32Array | number[]): void;
    set_fx(name: string, on: boolean): void;
    set_mode(m: number): void;
    /**
     * space mode (mode 3, the Office galaxy feeling, the owner 2026-12-17: "upgrade our engine to have the same effect and
     * feature to support at least this galaxy feeling"): the camera for the space pass, 16 floats: centre xyz, forward xyz,
     * right xyz, up xyz, fov (tan of half the height), black hole scale, galaxy turn (rad), on (0 or 1)
     */
    set_space(data: Float32Array | number[]): void;
    /**
     * office scene: flat sprite list, 11 floats each: tex, cx, cy, half w, half h, rot, r, g, b, a, add (0/1); logical 1280 x 720
     */
    set_sprites(data: Float32Array | number[]): void;
    /**
     * route A battle: stills from the manifest ({name: {w, h, feet, drawn_h, rim}})
     */
    setup_battle(stills_json: string): void;
    tex_id(name: string): number;
    time(): number;
    /**
     * change a texture in place (the town ground, redrawn on each turn, drag or zoom): the old one is dropped, the index
     * stays; one mip level, so a frequent upload costs only the copy (the owner, 2026-12-16: "B. Our engine, add texture
     * update to it")
     */
    update_texture(id: number, w: number, h: number, data: Uint8Array | number[]): void;
    vertex_count(): number;
}

export function start(canvas: HTMLCanvasElement, rigs_json: string, anims_json: string, show_json: string): Promise<Engine>;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_engine_free: (a: number, b: number) => void;
    readonly engine_act: (a: number, b: number, c: number, d: number) => void;
    readonly engine_add_font: (a: number, b: number, c: number, d: number) => [number, number];
    readonly engine_add_texture: (a: number, b: number, c: number, d: number, e: number) => number;
    readonly engine_add_texture_named: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => number;
    readonly engine_backend: (a: number) => [number, number];
    readonly engine_battle_ready: (a: number) => number;
    readonly engine_events: (a: number) => [number, number];
    readonly engine_frame: (a: number, b: number, c: number, d: number) => void;
    readonly engine_free_texture: (a: number, b: number) => void;
    readonly engine_fx_names: (a: number) => [number, number];
    readonly engine_set_auto: (a: number, b: number) => void;
    readonly engine_set_bodies: (a: number, b: number, c: number) => void;
    readonly engine_set_fx: (a: number, b: number, c: number, d: number) => void;
    readonly engine_set_mode: (a: number, b: number) => void;
    readonly engine_set_space: (a: number, b: number, c: number) => void;
    readonly engine_set_sprites: (a: number, b: number, c: number) => void;
    readonly engine_setup_battle: (a: number, b: number, c: number) => [number, number];
    readonly engine_tex_id: (a: number, b: number, c: number) => number;
    readonly engine_time: (a: number) => number;
    readonly engine_update_texture: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly engine_vertex_count: (a: number) => number;
    readonly start: (a: any, b: number, c: number, d: number, e: number, f: number, g: number) => any;
    readonly wasm_bindgen_4824cd55fa362f71___convert__closures_____invoke___js_sys_87abd1461b461a4f___Function_fn_wasm_bindgen_4824cd55fa362f71___JsValue_____wasm_bindgen_4824cd55fa362f71___sys__Undefined___js_sys_87abd1461b461a4f___Function_fn_wasm_bindgen_4824cd55fa362f71___JsValue_____wasm_bindgen_4824cd55fa362f71___sys__Undefined_______true_: (a: number, b: number, c: any, d: any) => void;
    readonly wasm_bindgen_4824cd55fa362f71___convert__closures_____invoke___wasm_bindgen_4824cd55fa362f71___JsValue__core_608f92abc48d28da___result__Result_____wasm_bindgen_4824cd55fa362f71___JsError___true_: (a: number, b: number, c: any) => [number, number];
    readonly wasm_bindgen_4824cd55fa362f71___convert__closures_____invoke___wasm_bindgen_4824cd55fa362f71___sys__JsNullable_wgpu_583a7de02948bba7___backend__webgpu__webgpu_sys__gen_GpuAdapter__GpuAdapter___core_608f92abc48d28da___result__Result_____wasm_bindgen_4824cd55fa362f71___JsError___true_: (a: number, b: number, c: any) => [number, number];
    readonly wasm_bindgen_4824cd55fa362f71___convert__closures_____invoke___wasm_bindgen_4824cd55fa362f71___sys__JsNullable_wgpu_583a7de02948bba7___backend__webgpu__webgpu_sys__gen_GpuAdapter__GpuAdapter___core_608f92abc48d28da___result__Result_____wasm_bindgen_4824cd55fa362f71___JsError___true__25: (a: number, b: number, c: any) => [number, number];
    readonly wasm_bindgen_4824cd55fa362f71___convert__closures_____invoke___wasm_bindgen_4824cd55fa362f71___sys__JsNullable_wgpu_583a7de02948bba7___backend__webgpu__webgpu_sys__gen_GpuAdapter__GpuAdapter___core_608f92abc48d28da___result__Result_____wasm_bindgen_4824cd55fa362f71___JsError___true__26: (a: number, b: number, c: any) => [number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_destroy_closure: (a: number, b: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
