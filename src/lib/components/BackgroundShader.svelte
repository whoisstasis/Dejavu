<script lang="ts">
  import { onMount } from 'svelte';

  let { paused = false }: { paused?: boolean } = $props();

  let canvas: HTMLCanvasElement | undefined = $state();

  const VERT_SRC = `#version 300 es
in vec2 a_pos;
void main() {
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

  // Clean-room 2-stage domain-warped fBM liquid shader quantized into a uniform dot-matrix grid.
  // Strictly uses dark/mid violet tones from the Dejavu palette (400-700 only; never 100/200/300).
  const FRAG_SRC = `#version 300 es
precision mediump float;

uniform vec2 u_res;
uniform float u_time;

out vec4 fragColor;

float hash(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float a = hash(i);
  float b = hash(i + vec2(1.0, 0.0));
  float c = hash(i + vec2(0.0, 1.0));
  float d = hash(i + vec2(1.0, 1.0));
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  mat2 rot = mat2(0.8, 0.6, -0.6, 0.8);
  for (int i = 0; i < 4; i++) {
    v += a * noise(p);
    p = rot * p * 2.02;
    a *= 0.5;
  }
  return v;
}

vec3 rampSecondary(float t) {
  vec3 c0 = vec3(0.047, 0.035, 0.094); // #0c0918 void
  vec3 c1 = vec3(0.145, 0.063, 0.282); // #251048 secondary-700
  vec3 c2 = vec3(0.286, 0.149, 0.518); // #492684 secondary-600
  vec3 c3 = vec3(0.439, 0.239, 0.776); // #703dc6 secondary-500
  vec3 c4 = vec3(0.561, 0.420, 0.867); // #8f6bdd secondary-400
  if (t < 0.25) return mix(c0, c1, t / 0.25);
  if (t < 0.55) return mix(c1, c2, (t - 0.25) / 0.30);
  if (t < 0.82) return mix(c2, c3, (t - 0.55) / 0.27);
  return mix(c3, c4, (t - 0.82) / 0.18 * 0.75);
}

vec3 rampTertiary(float t) {
  vec3 c0 = vec3(0.047, 0.035, 0.094); // #0c0918 void
  vec3 c1 = vec3(0.086, 0.067, 0.169); // #16112b tertiary-700
  vec3 c2 = vec3(0.208, 0.169, 0.357); // #352b5b tertiary-600
  vec3 c3 = vec3(0.337, 0.282, 0.565); // #564890 tertiary-500
  vec3 c4 = vec3(0.475, 0.427, 0.694); // #796db1 tertiary-400
  if (t < 0.25) return mix(c0, c1, t / 0.25);
  if (t < 0.55) return mix(c1, c2, (t - 0.25) / 0.30);
  if (t < 0.82) return mix(c2, c3, (t - 0.55) / 0.27);
  return mix(c3, c4, (t - 0.82) / 0.18 * 0.75);
}

vec3 rampPrimary(float t) {
  vec3 c0 = vec3(0.012, 0.078, 0.102); // #03141a primary-700
  vec3 c1 = vec3(0.063, 0.200, 0.251); // #103340 primary-600
  vec3 c2 = vec3(0.122, 0.337, 0.412); // #1f5669 primary-500
  vec3 c3 = vec3(0.188, 0.482, 0.584); // #307b95 primary-400
  if (t < 0.33) return mix(c0, c1, t / 0.33);
  if (t < 0.68) return mix(c1, c2, (t - 0.33) / 0.35);
  return mix(c2, c3, (t - 0.68) / 0.32 * 0.85);
}

void main() {
  float cellSize = 6.0;
  vec2 cellIdx = floor(gl_FragCoord.xy / cellSize);
  vec2 cellCenter = (cellIdx + 0.5) * cellSize;
  vec2 local = fract(gl_FragCoord.xy / cellSize) - 0.5;

  float minDim = min(u_res.x, u_res.y);
  vec2 p = (cellCenter - 0.5 * u_res) / max(minDim, 1.0) * 2.1;

  float t = u_time * 0.16;
  vec2 q = vec2(
    fbm(p + vec2(0.0, 0.0) + t),
    fbm(p + vec2(5.2, 1.3) - t * 0.8)
  );
  vec2 r = vec2(
    fbm(p + 2.6 * q + vec2(1.7, 9.2) + t * 0.65),
    fbm(p + 2.6 * q + vec2(8.3, 2.8) - t * 0.55)
  );

  float v = fbm(p + 2.2 * r);
  v = smoothstep(0.14, 0.80, v);

  // Secondary warped field selects between secondary (violet), tertiary (indigo), and subtle primary (teal) veins.
  float h = fbm(p * 1.15 - r * 1.1 + vec2(3.1, 7.4) + t * 0.45);
  vec3 sec = rampSecondary(v);
  vec3 ter = rampTertiary(v);
  vec3 pri = rampPrimary(v);

  vec3 baseCol = mix(sec, ter, smoothstep(0.32, 0.64, h));
  float priMask = smoothstep(0.60, 0.82, h) * smoothstep(0.28, 0.78, v) * 0.55;
  vec3 finalCol = mix(baseCol, pri, priMask);

  // Uniform LED/dot-matrix cell mask: slightly lifted brightness while staying restrained for text contrast.
  float radius = mix(0.25, 0.45, v);
  float d = length(local);
  float dotMask = smoothstep(radius + 0.08, radius - 0.08, d);

  vec3 gap = vec3(0.039, 0.028, 0.078);
  vec3 col = mix(gap, finalCol, dotMask * mix(0.62, 1.0, v));

  fragColor = vec4(col, 1.0);
}`;

  function compile(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader | null {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.error('BackgroundShader compile error:', gl.getShaderInfoLog(shader));
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  }

  onMount(() => {
    const el = canvas;
    if (!el) return;
    const gl = el.getContext('webgl2', {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      powerPreference: 'low-power',
    });
    if (!gl) return;

    const vs = compile(gl, gl.VERTEX_SHADER, VERT_SRC);
    const fs = compile(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) return;

    const prog = gl.createProgram();
    if (!prog) return;
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      console.error('BackgroundShader link error:', gl.getProgramInfoLog(prog));
      return;
    }

    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const aPos = gl.getAttribLocation(prog, 'a_pos');
    gl.enableVertexAttribArray(aPos);
    gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);

    const uRes = gl.getUniformLocation(prog, 'u_res');
    const uTime = gl.getUniformLocation(prog, 'u_time');

    const resize = () => {
      // Keep dpr = 1 so GPU usage stays negligible on high-DPI monitors.
      const w = Math.max(1, Math.floor(window.innerWidth));
      const h = Math.max(1, Math.floor(window.innerHeight));
      if (el.width !== w || el.height !== h) {
        el.width = w;
        el.height = h;
      }
      gl.viewport(0, 0, w, h);
    };

    const draw = (timeSec: number) => {
      gl.useProgram(prog);
      gl.bindVertexArray(vao);
      gl.uniform2f(uRes, el.width, el.height);
      gl.uniform1f(uTime, timeSec);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };

    const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
    let focused = document.hasFocus();
    let raf = 0;
    let lastDraw = 0;
    let elapsed = 0;
    let prevTs = 0;

    const shouldAnimate = () => !paused && !document.hidden && focused && !reducedMotion.matches;

    const frame = (ts: number) => {
      raf = 0;
      if (!shouldAnimate()) return;
      if (prevTs === 0) prevTs = ts;
      const dt = (ts - prevTs) / 1000;
      prevTs = ts;
      // Cap at ~30 FPS.
      if (ts - lastDraw >= 33) {
        lastDraw = ts;
        elapsed += Math.min(dt, 0.1);
        draw(elapsed);
      }
      raf = requestAnimationFrame(frame);
    };

    const sync = () => {
      if (shouldAnimate()) {
        if (!raf) {
          prevTs = 0;
          raf = requestAnimationFrame(frame);
        }
      } else if (raf) {
        cancelAnimationFrame(raf);
        raf = 0;
      }
    };

    const onResize = () => {
      resize();
      draw(elapsed);
    };
    const onFocus = () => {
      focused = true;
      sync();
    };
    const onBlur = () => {
      focused = false;
      sync();
    };

    resize();
    draw(0);
    sync();

    window.addEventListener('resize', onResize);
    window.addEventListener('focus', onFocus);
    window.addEventListener('blur', onBlur);
    document.addEventListener('visibilitychange', sync);
    reducedMotion.addEventListener('change', sync);

    return () => {
      if (raf) cancelAnimationFrame(raf);
      window.removeEventListener('resize', onResize);
      window.removeEventListener('focus', onFocus);
      window.removeEventListener('blur', onBlur);
      document.removeEventListener('visibilitychange', sync);
      reducedMotion.removeEventListener('change', sync);
      gl.deleteBuffer(buf);
      gl.deleteVertexArray(vao);
      gl.deleteProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
    };
  });
</script>

<canvas class="bg-shader" bind:this={canvas} aria-hidden="true"></canvas>

<style>
  .bg-shader {
    position: fixed;
    inset: 0;
    z-index: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    display: block;
  }
</style>
