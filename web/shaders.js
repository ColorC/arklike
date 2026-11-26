// Crisp cel-shaded bright VFX overlay (light-blade slashes, double rings,
// radial starburst halos, projectile light-bolts, and snappy spark bursts).
// Uses WebGL GLSL with hard-stepped cel edges (no muddy blur) plus a matching
// sharp Canvas2D fallback.

const QUAD_VS = `
attribute vec2 aPos;
varying vec2 vUv;
void main() {
  vUv = aPos * 0.5 + 0.5;
  gl_Position = vec4(aPos, 0.0, 1.0);
}
`;

// Cel-stepped SDF fragment shader (48 concurrent effects):
// kind 0 = crisp expanding double shockwave ring + 4-point star flash
// kind 1 = razor-sharp light-blade slash arc/streak with bright white core
// kind 2 = crisp radial skill/heal burst (double halo + 8-ray starburst)
// kind 3 = crisp projectile light-bolt diamond + tapered streak tail
// kind 4 = snappy radial particle spark burst (8 crisp flying shards)
const VFX_FS = `
precision mediump float;
varying vec2 vUv;
uniform vec2 uRes;
uniform float uTime;
uniform int uCount;
uniform vec4 uP0[48];
uniform vec4 uP1[48];
uniform vec4 uCol[48];

float segDist(vec2 p, vec2 a, vec2 b, out float h) {
  vec2 pa = p - a;
  vec2 ba = b - a;
  float denom = max(dot(ba, ba), 0.0001);
  h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
  return length(pa - ba * h);
}

void main() {
  vec2 px = vec2(vUv.x * uRes.x, (1.0 - vUv.y) * uRes.y);
  vec3 acc = vec3(0.0);
  float alphaAcc = 0.0;

  for (int i = 0; i < 48; i++) {
    if (i >= uCount) break;
    vec4 p0 = uP0[i];
    vec4 p1 = uP1[i];
    vec4 col = uCol[i];
    float t = p1.x;
    float rad = p1.y;
    float kind = p1.z;
    float power = p1.w;

    if (kind < 0.5) {
      // Crisp cel shockwave double ring + early 4-point cross flash
      vec2 q = px - p0.xy;
      float d = length(q);
      float ease = 1.0 - pow(1.0 - t, 2.6);
      float curR = mix(rad * 0.20, rad, ease);
      float thick = mix(rad * 0.14, 1.8, t);
      float outerRing = 1.0 - smoothstep(thick * 0.45, thick * 0.55 + 1.1, abs(d - curR));
      float innerR = curR * 0.68;
      float innerRing = (1.0 - smoothstep(1.2, 2.4, abs(d - innerR))) * 0.7;
      // 4-point cel impact star in first 45% of lifetime
      float starFade = max(0.0, 1.0 - t * 2.2);
      float sx = max(abs(q.x) * 0.25, abs(q.y));
      float sy = max(abs(q.y) * 0.25, abs(q.x));
      float starR = rad * 0.52 * (0.4 + 0.6 * starFade);
      float star = (1.0 - smoothstep(starR * 0.18, starR * 0.22 + 1.2, min(sx, sy)))
                 * (1.0 - smoothstep(starR * 0.85, starR + 1.5, d)) * starFade;
      float fade = 1.0 - smoothstep(0.55, 1.0, t);
      float body = max(outerRing, innerRing) * fade;
      vec3 c = col.rgb * body + vec3(1.0) * (star * 0.95 + outerRing * 0.35 * (1.0 - t));
      float a = max(body, star) * col.a * power;
      acc += c * power;
      alphaAcc += a;
    } else if (kind < 1.5) {
      // Crisp tapered light-blade slash with hot white core and vivid outer rim
      vec2 a = p0.xy;
      vec2 b = p0.zw;
      vec2 dir = b - a;
      float len = max(length(dir), 1.0);
      vec2 fwd = dir / len;
      vec2 perp = vec2(-fwd.y, fwd.x);
      // Slight dynamic bow to feel like a snappy anime blade arc
      float sweep = mix(-0.18, 0.22, t);
      vec2 mid = (a + b) * 0.5 + perp * (rad * sweep);
      float h = 0.0;
      float d1 = segDist(px, a, mid, h);
      float h2 = 0.0;
      float d2 = segDist(px, mid, b, h2);
      float d = min(d1, d2);
      float u = d1 < d2 ? h * 0.5 : 0.5 + h2 * 0.5;
      float profile = sin(u * 3.14159265);
      float halfW = max(1.6, rad * 0.20 * profile * (1.0 - t * 0.55));
      float outer = 1.0 - smoothstep(halfW - 1.0, halfW + 1.1, d);
      float core = 1.0 - smoothstep(halfW * 0.42 - 0.6, halfW * 0.42 + 0.9, d);
      float fade = 1.0 - smoothstep(0.45, 1.0, t);
      vec3 c = mix(col.rgb, vec3(1.0, 1.0, 1.0), core * 0.88) * outer * fade;
      acc += c * power;
      alphaAcc += outer * fade * col.a * power;
    } else if (kind < 2.5) {
      // Crisp radial skill / heal burst: twin cel rings + 8 sharp light rays
      vec2 q = px - p0.xy;
      float d = length(q);
      float ease = 1.0 - pow(1.0 - t, 2.2);
      float curR = mix(rad * 0.22, rad, ease);
      float ring1 = 1.0 - smoothstep(2.0, 3.4, abs(d - curR));
      float ring2 = (1.0 - smoothstep(1.2, 2.4, abs(d - curR * 0.72))) * 0.8;
      float ang = atan(q.y, q.x) + t * 1.1;
      float rayWave = abs(cos(ang * 4.0));
      float rays = smoothstep(0.84, 0.92, rayWave)
                 * (1.0 - smoothstep(curR * 0.92, curR * 1.05 + 1.5, d))
                 * smoothstep(curR * 0.20, curR * 0.36, d);
      float fade = 1.0 - smoothstep(0.50, 1.0, t);
      float shape = max(max(ring1, ring2), rays * 0.78) * fade;
      vec3 c = mix(col.rgb, vec3(1.0), (ring1 * 0.45 + rays * 0.35) * (1.0 - t * 0.5)) * shape;
      acc += c * power;
      alphaAcc += shape * col.a * power;
    } else if (kind < 3.5) {
      // Crisp projectile bolt head + clean tapered streak
      float h = 0.0;
      float d = segDist(px, p0.xy, p0.zw, h);
      float w = max(1.5, rad * (0.14 + 0.34 * h));
      float tail = (1.0 - smoothstep(w - 0.8, w + 1.0, d)) * (0.25 + 0.75 * h);
      float hd = length(px - p0.zw);
      float headOuter = 1.0 - smoothstep(rad * 0.42, rad * 0.42 + 1.4, hd);
      float headCore = 1.0 - smoothstep(rad * 0.22, rad * 0.22 + 1.0, hd);
      float shape = max(tail * 0.85, headOuter);
      vec3 c = mix(col.rgb, vec3(1.0), headCore * 0.92) * shape;
      acc += c * power;
      alphaAcc += shape * col.a * power;
    } else {
      // Snappy 8-shard radial particle spark burst (crisp cel diamonds flying outward)
      vec2 q = px - p0.xy;
      float ease = 1.0 - pow(1.0 - t, 2.4);
      float distOut = mix(rad * 0.14, rad, ease);
      float fade = 1.0 - smoothstep(0.55, 1.0, t);
      float shardSize = mix(rad * 0.16, rad * 0.04, t);
      float hit = 0.0;
      float coreHit = 0.0;
      for (int k = 0; k < 8; k++) {
        float fk = float(k);
        float ang = fk * 0.78539816 + p0.z;
        float speedMul = 0.78 + 0.32 * mod(fk, 2.0);
        vec2 dir = vec2(cos(ang), sin(ang));
        vec2 perp = vec2(-dir.y, dir.x);
        vec2 cpos = dir * (distOut * speedMul);
        vec2 rel = q - cpos;
        float along = abs(dot(rel, dir)) / max(shardSize * 1.65, 1.5);
        float across = abs(dot(rel, perp)) / max(shardSize * 0.52, 1.1);
        float dia = along + across;
        float s = 1.0 - smoothstep(0.78, 1.05, dia);
        float sc = 1.0 - smoothstep(0.32, 0.55, dia);
        hit = max(hit, s);
        coreHit = max(coreHit, sc);
      }
      vec3 c = mix(col.rgb, vec3(1.0), coreHit * 0.85) * hit * fade;
      acc += c * power;
      alphaAcc += hit * fade * col.a * power;
    }
  }

  gl_FragColor = vec4(acc, clamp(alphaAcc, 0.0, 1.0));
}
`;

export class ShaderVfx {
  constructor(canvas) {
    this.canvas = canvas;
    this.enabled = true;
    this.effects = [];
    this.trails = new Map();
    this.gl = null;
    this.prog = null;
    this.ctx2d = null;
    this.seed = 0;
    this.initWebGL();
  }

  initWebGL() {
    try {
      const gl = this.canvas.getContext("webgl", {
        alpha: true,
        premultipliedAlpha: true,
        antialias: true,
        preserveDrawingBuffer: true,
      });
      if (!gl) {
        this.ctx2d = this.canvas.getContext("2d");
        return;
      }
      const compile = (type, src) => {
        const sh = gl.createShader(type);
        gl.shaderSource(sh, src);
        gl.compileShader(sh);
        if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
          throw new Error(gl.getShaderInfoLog(sh) || "shader compile failed");
        }
        return sh;
      };
      const prog = gl.createProgram();
      gl.attachShader(prog, compile(gl.VERTEX_SHADER, QUAD_VS));
      gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, VFX_FS));
      gl.linkProgram(prog);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        throw new Error(gl.getProgramInfoLog(prog) || "program link failed");
      }
      const buf = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
      const loc = gl.getAttribLocation(prog, "aPos");
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
      gl.useProgram(prog);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      this.gl = gl;
      this.prog = prog;
      this.uRes = gl.getUniformLocation(prog, "uRes");
      this.uTime = gl.getUniformLocation(prog, "uTime");
      this.uCount = gl.getUniformLocation(prog, "uCount");
      this.uP0 = gl.getUniformLocation(prog, "uP0");
      this.uP1 = gl.getUniformLocation(prog, "uP1");
      this.uCol = gl.getUniformLocation(prog, "uCol");
    } catch (_e) {
      this.gl = null;
      this.ctx2d = this.canvas.getContext("2d");
    }
  }

  get backendName() {
    return this.gl ? "Crisp Cel WebGL VFX" : "Crisp Cel Canvas2D VFX";
  }

  resize(w, h) {
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
      if (this.gl) this.gl.viewport(0, 0, w, h);
    }
  }

  clear() {
    this.effects = [];
    this.trails.clear();
  }

  spawnRing(x, y, radius, color, durationMs = 340, power = 1.15) {
    this.effects.push({ kind: 0, x0: x, y0: y, x1: x, y1: y, radius, color, power, t0: performance.now(), dur: durationMs });
  }

  spawnSlash(x0, y0, x1, y1, radius, color, durationMs = 210, power = 1.25) {
    this.effects.push({ kind: 1, x0, y0, x1, y1, radius, color, power, t0: performance.now(), dur: durationMs });
  }

  spawnPulse(x, y, radius, color, durationMs = 480, power = 1.15) {
    this.effects.push({ kind: 2, x0: x, y0: y, x1: x, y1: y, radius, color, power, t0: performance.now(), dur: durationMs });
  }

  spawnBurst(x, y, radius, color, durationMs = 320, power = 1.2) {
    this.seed = (this.seed + 1) % 37;
    const rot = (this.seed * 0.6180339) * Math.PI * 2;
    this.effects.push({ kind: 4, x0: x, y0: y, x1: rot, y1: 0, radius, color, power, t0: performance.now(), dur: durationMs });
  }

  render(now, projectiles, tileSize) {
    const w = this.canvas.width, h = this.canvas.height;
    if (!this.enabled) {
      if (this.gl) {
        this.gl.clearColor(0, 0, 0, 0);
        this.gl.clear(this.gl.COLOR_BUFFER_BIT);
      } else if (this.ctx2d) {
        this.ctx2d.clearRect(0, 0, w, h);
      }
      return;
    }

    this.effects = this.effects.filter((e) => now - e.t0 < e.dur);
    const items = [];

    for (const e of this.effects) {
      if (items.length >= 38) break;
      const p = Math.min(1, Math.max(0, (now - e.t0) / e.dur));
      items.push({ x0: e.x0, y0: e.y0, x1: e.x1, y1: e.y1, p, rad: e.radius, kind: e.kind, power: e.power, col: e.color });
    }

    const activeProj = new Set();
    for (const pr of projectiles || []) {
      activeProj.add(pr.id);
      const px = pr.pos[0] * tileSize + tileSize * 0.5;
      const py = pr.pos[1] * tileSize + tileSize * 0.5;
      const prev = this.trails.get(pr.id) || [px - 12, py];
      if (items.length < 48) {
        const col = pr.team === "player" ? [0.28, 0.90, 1.0, 1.0] : [1.0, 0.36, 0.42, 1.0];
        items.push({ x0: prev[0], y0: prev[1], x1: px, y1: py, p: 0.2, rad: tileSize * 0.26, kind: 3, power: 1.25, col });
      }
      this.trails.set(pr.id, [px, py]);
    }
    for (const k of [...this.trails.keys()]) {
      if (!activeProj.has(k)) this.trails.delete(k);
    }

    if (this.gl) {
      const gl = this.gl;
      gl.viewport(0, 0, w, h);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      if (items.length === 0) return;
      const p0 = new Float32Array(48 * 4);
      const p1 = new Float32Array(48 * 4);
      const col = new Float32Array(48 * 4);
      items.forEach((it, i) => {
        p0.set([it.x0, it.y0, it.x1, it.y1], i * 4);
        p1.set([it.p, it.rad, it.kind, it.power], i * 4);
        col.set(it.col, i * 4);
      });
      gl.useProgram(this.prog);
      gl.uniform2f(this.uRes, w, h);
      gl.uniform1f(this.uTime, now * 0.001);
      gl.uniform1i(this.uCount, items.length);
      gl.uniform4fv(this.uP0, p0);
      gl.uniform4fv(this.uP1, p1);
      gl.uniform4fv(this.uCol, col);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    } else if (this.ctx2d) {
      const ctx = this.ctx2d;
      ctx.clearRect(0, 0, w, h);
      ctx.save();
      ctx.globalCompositeOperation = "lighter";
      for (const it of items) {
        const rgba = (a) => `rgba(${Math.round(it.col[0] * 255)},${Math.round(it.col[1] * 255)},${Math.round(it.col[2] * 255)},${a.toFixed(3)})`;
        const fade = Math.max(0, 1 - it.p);
        if (it.kind === 0 || it.kind === 2) {
          ctx.strokeStyle = rgba(fade);
          ctx.lineWidth = Math.max(2.2, it.rad * 0.11 * fade);
          ctx.beginPath();
          ctx.arc(it.x0, it.y0, it.rad * (0.2 + 0.8 * it.p), 0, Math.PI * 2);
          ctx.stroke();
        } else if (it.kind === 4) {
          ctx.fillStyle = rgba(fade);
          const dist = it.rad * (0.15 + 0.85 * it.p);
          for (let k = 0; k < 8; k++) {
            const ang = k * Math.PI * 0.25 + it.x1;
            const sx = it.x0 + Math.cos(ang) * dist;
            const sy = it.y0 + Math.sin(ang) * dist;
            ctx.beginPath();
            ctx.arc(sx, sy, Math.max(1.5, 4 * fade), 0, Math.PI * 2);
            ctx.fill();
          }
        } else {
          ctx.strokeStyle = rgba(fade);
          ctx.lineWidth = Math.max(3, it.rad * 0.24 * fade);
          ctx.beginPath();
          ctx.moveTo(it.x0, it.y0);
          ctx.lineTo(it.x1, it.y1);
          ctx.stroke();
        }
      }
      ctx.restore();
    }
  }
}
