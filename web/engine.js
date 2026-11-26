// Thin wrapper around the td_wasm WebAssembly module (4-function C ABI + JSON).
// Works in browsers and in Node.js (pass module bytes to `Engine.fromBytes`).

export class Engine {
  constructor(instance) {
    this.x = instance.exports;
    this.enc = new TextEncoder();
    this.dec = new TextDecoder();
  }

  static async fromUrl(url) {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`cannot load ${url}: ${res.status}`);
    const bytes = await res.arrayBuffer();
    return Engine.fromBytes(bytes);
  }

  static async fromBytes(bytes) {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new Engine(instance);
  }

  call(request) {
    const x = this.x;
    const data = this.enc.encode(JSON.stringify(request));
    const ptr = x.gt_alloc(data.length);
    new Uint8Array(x.memory.buffer, ptr, data.length).set(data);
    const out = x.gt_call(ptr, data.length);
    const len = x.gt_result_len();
    const text = this.dec.decode(new Uint8Array(x.memory.buffer, out, len).slice());
    x.gt_free(ptr, data.length);
    return JSON.parse(text);
  }
}
