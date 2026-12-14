import React, { useEffect, useRef } from "react";
import { WatermarkState } from "../types";

interface Props {
  layer: "back" | "front";
  ratio: number;
  state: WatermarkState;
  size: number;
  className?: string;
}

const VERT_SRC = `
attribute vec2 a_pos;
varying vec2 v_uv;
void main() {
  v_uv = a_pos * 0.5 + 0.5;
  gl_Position = vec4(a_pos, 0.0, 1.0);
}
`;

const FRAG_SRC = `
precision highp float;
varying vec2 v_uv;

uniform float u_time;
uniform float u_level;
uniform float u_layer; // 0.0 = back, 1.0 = front
uniform vec3 u_colTop;
uniform vec3 u_colMid;
uniform vec3 u_colDeep;
uniform vec3 u_colRim;

float hash(float n) {
  return fract(sin(n) * 43758.5453123);
}

float waveFront(float x, float t) {
  return sin(x * 3.0 + t * 1.35) * 0.052
       + sin(x * 5.6 - t * 0.95) * 0.018
       + cos(x * 1.9 + t * 0.7) * 0.014;
}

float waveBack(float x, float t) {
  return sin(x * 2.6 - t * 1.0 + 1.1) * 0.044
       + cos(x * 4.8 + t * 0.8) * 0.015;
}

void main() {
  vec2 p = (v_uv - 0.5) * 2.0;
  float r = length(p);
  float circleMask = smoothstep(1.0, 0.975, r);
  if (circleMask <= 0.001) {
    discard;
  }

  float z = sqrt(max(0.0, 1.0 - r * r));
  vec3 N = vec3(p.x, p.y, z);
  float ndotv = z;

  // Keep wave gracefully around the Elk's lower body/chest so its face & antlers ALWAYS shine clearly
  float baseY = mix(-0.56, -0.10, u_level);
  // Subtle bowl/cradle curve so the glowing liquid rises softly along the left/right glass walls
  float cradleCurve = 0.09 * p.x * p.x;
  float sphereBend = (1.0 - z) * 0.04;

  if (u_layer < 0.5) {
    // ================= BACK LAYER =================
    // Deep smoked glass interior (dark transparent dome like concept art)
    vec3 glassBg = mix(
      vec3(0.09, 0.08, 0.10),
      vec3(0.15, 0.13, 0.15),
      smoothstep(-0.2, 0.85, p.y)
    );
    // Soft warm glow behind the Elk
    float ambientGlow = exp(-length((p - vec2(0.0, -0.15)) * vec2(1.05, 1.0)) * 2.4);
    vec3 col = glassBg + u_colMid * ambientGlow * 0.28;
    float alpha = 0.64;

    // Rear translucent liquid wave
    float by = baseY + 0.065 + cradleCurve + waveBack(p.x, u_time) + sphereBend * 0.5;
    float inBackLiquid = smoothstep(by + 0.022, by - 0.014, p.y);
    if (inBackLiquid > 0.001) {
      float depth = clamp((by - p.y) / 0.95, 0.0, 1.0);
      vec3 liqCol = mix(u_colTop * 0.88, u_colMid * 0.82, smoothstep(0.0, 0.5, depth));
      liqCol = mix(liqCol, u_colDeep * 0.85, smoothstep(0.5, 1.0, depth));
      float rearCrest = exp(-abs(p.y - by) * 32.0);
      liqCol += u_colRim * rearCrest * 0.30;
      col = mix(col, liqCol, inBackLiquid * 0.78);
      alpha = mix(alpha, 0.84, inBackLiquid);
    }

    gl_FragColor = vec4(col, alpha * circleMask);
    return;
  }

  // ================= FRONT LAYER =================
  vec3 outCol = vec3(0.0);
  float outAlpha = 0.0;

  // 1. Rich translucent front liquid wave (honey-amber / emerald / ruby, NEVER blown out white)
  float fy = baseY + cradleCurve + waveFront(p.x, u_time) - sphereBend;
  float inFrontLiquid = smoothstep(fy + 0.020, fy - 0.014, p.y);

  if (inFrontLiquid > 0.001) {
    float depth = clamp((fy - p.y) / max(0.32, baseY + 1.0), 0.0, 1.0);
    vec3 liqCol = mix(u_colTop, u_colMid, smoothstep(0.0, 0.45, depth));
    liqCol = mix(liqCol, u_colDeep, smoothstep(0.45, 0.95, depth));

    // Subtle internal caustic ripples
    float c1 = sin(p.x * 6.0 + u_time * 1.4 + p.y * 3.8) * 0.5 + 0.5;
    float c2 = cos(p.x * 8.5 - u_time * 1.1 - p.y * 4.5) * 0.5 + 0.5;
    float caustic = pow(c1 * c2, 2.2) * (1.0 - depth * 0.4);
    liqCol += u_colRim * caustic * 0.18;

    // Warm glowing focal pool at bottom pole (subtle, rich amber-gold, not white)
    float bottomPool = exp(-length((p - vec2(0.0, -0.82)) * vec2(1.0, 1.8)) * 2.8);
    liqCol += u_colRim * bottomPool * 0.36;

    // Translucent alpha so the Elk's curled body glows warmly through the liquid
    float liqAlpha = mix(0.48, 0.80, smoothstep(0.0, 0.85, depth));
    outCol = liqCol;
    outAlpha = inFrontLiquid * liqAlpha;
  }

  // 2. Crisp luminous wave meniscus highlight ribbon
  float distCrest = abs(p.y - fy);
  float crestLine = exp(-distCrest * 38.0);
  outCol = mix(outCol, u_colRim, clamp(crestLine * 0.72, 0.0, 1.0));
  outAlpha = clamp(outAlpha + crestLine * 0.55, 0.0, 1.0);

  // 3. Delicate floating firefly dust motes in the upper glass dome
  for (int i = 0; i < 12; i++) {
    float fi = float(i);
    float seedX = hash(fi * 17.3 + 1.1);
    float seedY = hash(fi * 31.7 + 4.2);
    float speed = 0.045 + hash(fi * 11.9) * 0.055;
    float spX = (seedX - 0.5) * 1.44 + sin(u_time * 0.65 + fi * 2.1) * 0.05;
    float spY = fract(seedY + u_time * speed) * 1.45 - 0.65;
    float d = length(p - vec2(spX, spY));
    float rad = 0.012 + hash(fi * 7.3) * 0.012;
    float twinkle = 0.25 + 0.75 * pow(sin(u_time * (1.4 + hash(fi) * 1.6) + fi * 3.1) * 0.5 + 0.5, 2.0);
    float glow = exp(-d / rad) * twinkle * smoothstep(0.95, 0.74, r);
    outCol += u_colRim * glow * 0.55;
    outAlpha = clamp(outAlpha + glow * 0.38, 0.0, 1.0);
  }

  // 4. Apple-Grade Physical Glass Shell (subtle, razor-sharp Fresnel + curved arcs)
  float fresnel = pow(1.0 - ndotv, 4.2);
  float bottomFactor = smoothstep(0.10, -0.75, p.y);
  vec3 rimColor = mix(vec3(0.88, 0.90, 0.95), u_colRim, bottomFactor * 0.85);
  float rimStrength = fresnel * mix(0.38, 0.58, bottomFactor);
  outCol += rimColor * rimStrength;
  outAlpha = clamp(outAlpha + rimStrength * 0.52, 0.0, 1.0);

  // Thin crisp outer glass rim line
  float edgeLine = smoothstep(0.935, 0.978, r) * smoothstep(1.0, 0.978, r);
  outCol += rimColor * edgeLine * 0.55;
  outAlpha = clamp(outAlpha + edgeLine * 0.50, 0.0, 1.0);

  // Curved upper-left & upper-right glass reflection arcs (matching concept art)
  vec3 L1 = normalize(vec3(-0.48, 0.64, 0.60));
  vec3 H1 = normalize(L1 + vec3(0.0, 0.0, 1.0));
  float specSharp = pow(max(0.0, dot(N, H1)), 72.0) * 0.28;
  float arcLeft = smoothstep(0.74, 0.89, r) * smoothstep(0.95, 0.88, r)
                * smoothstep(-0.05, 0.52, -p.x) * smoothstep(0.15, 0.75, p.y);
  float arcRight = smoothstep(0.78, 0.91, r) * smoothstep(0.96, 0.91, r)
                 * smoothstep(0.18, 0.70, p.x) * smoothstep(0.08, 0.68, p.y);

  float totalSpec = specSharp + arcLeft * 0.34 + arcRight * 0.28;
  outCol += vec3(1.0, 0.98, 0.95) * totalSpec;
  outAlpha = clamp(outAlpha + totalSpec * 0.55, 0.0, 1.0);

  // Bottom refractive glass rim bounce
  float bottomArc = smoothstep(0.78, 0.93, r) * smoothstep(0.99, 0.93, r)
                  * smoothstep(-0.40, -0.82, p.y);
  outCol += u_colRim * bottomArc * 0.48;
  outAlpha = clamp(outAlpha + bottomArc * 0.48, 0.0, 1.0);

  // Soft filmic tone-map so colors stay rich and NEVER clip to flat white
  outCol = outCol / (vec3(1.0) + outCol * 0.22);

  gl_FragColor = vec4(clamp(outCol, 0.0, 1.0), clamp(outAlpha, 0.0, 1.0) * circleMask);
}
`;

const SHADER_PALETTE: Record<
  WatermarkState,
  {
    top: [number, number, number];
    mid: [number, number, number];
    deep: [number, number, number];
    rim: [number, number, number];
  }
> = {
  healthy: {
    top: [0.22, 0.82, 0.56],
    mid: [0.05, 0.54, 0.34],
    deep: [0.02, 0.34, 0.21],
    rim: [0.62, 1.0, 0.84],
  },
  sleepy: {
    top: [0.95, 0.64, 0.14],
    mid: [0.80, 0.38, 0.04],
    deep: [0.58, 0.22, 0.02],
    rim: [1.0, 0.86, 0.44],
  },
  dizzy: {
    top: [0.94, 0.34, 0.24],
    mid: [0.74, 0.13, 0.10],
    deep: [0.48, 0.06, 0.05],
    rim: [1.0, 0.66, 0.54],
  },
};

function compileShader(gl: WebGLRenderingContext, type: number, src: string) {
  const s = gl.createShader(type);
  if (!s) return null;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    gl.deleteShader(s);
    return null;
  }
  return s;
}

export const CrystalOrbShader: React.FC<Props> = ({
  layer,
  ratio,
  state,
  size,
  className,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const targetLevelRef = useRef(ratio);
  const currentLevelRef = useRef(ratio);
  const stateRef = useRef<WatermarkState>(state);

  targetLevelRef.current = Math.max(0.24, Math.min(0.88, ratio));
  stateRef.current = state;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 2, 2);
    canvas.width = Math.round(size * dpr);
    canvas.height = Math.round(size * dpr);

    const gl = canvas.getContext("webgl", {
      alpha: true,
      antialias: true,
      premultipliedAlpha: false,
      preserveDrawingBuffer: false,
    });
    if (!gl) return;

    const vs = compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) return;

    const prog = gl.createProgram();
    if (!prog) return;
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return;

    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      gl.STATIC_DRAW
    );

    const aPos = gl.getAttribLocation(prog, "a_pos");
    const uTime = gl.getUniformLocation(prog, "u_time");
    const uLevel = gl.getUniformLocation(prog, "u_level");
    const uLayer = gl.getUniformLocation(prog, "u_layer");
    const uColTop = gl.getUniformLocation(prog, "u_colTop");
    const uColMid = gl.getUniformLocation(prog, "u_colMid");
    const uColDeep = gl.getUniformLocation(prog, "u_colDeep");
    const uColRim = gl.getUniformLocation(prog, "u_colRim");

    let curTop = [...SHADER_PALETTE[stateRef.current].top];
    let curMid = [...SHADER_PALETTE[stateRef.current].mid];
    let curDeep = [...SHADER_PALETTE[stateRef.current].deep];
    let curRim = [...SHADER_PALETTE[stateRef.current].rim];

    const start = performance.now();
    let raf = 0;

    const render = (now: number) => {
      raf = requestAnimationFrame(render);
      const t = (now - start) * 0.001;

      currentLevelRef.current += (targetLevelRef.current - currentLevelRef.current) * 0.08;
      const targetPal = SHADER_PALETTE[stateRef.current];
      for (let i = 0; i < 3; i++) {
        curTop[i] += (targetPal.top[i] - curTop[i]) * 0.08;
        curMid[i] += (targetPal.mid[i] - curMid[i]) * 0.08;
        curDeep[i] += (targetPal.deep[i] - curDeep[i]) * 0.08;
        curRim[i] += (targetPal.rim[i] - curRim[i]) * 0.08;
      }

      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.useProgram(prog);

      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.enableVertexAttribArray(aPos);
      gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);

      gl.uniform1f(uTime, t);
      gl.uniform1f(uLevel, currentLevelRef.current);
      gl.uniform1f(uLayer, layer === "back" ? 0.0 : 1.0);
      gl.uniform3f(uColTop, curTop[0], curTop[1], curTop[2]);
      gl.uniform3f(uColMid, curMid[0], curMid[1], curMid[2]);
      gl.uniform3f(uColDeep, curDeep[0], curDeep[1], curDeep[2]);
      gl.uniform3f(uColRim, curRim[0], curRim[1], curRim[2]);

      gl.drawArrays(gl.TRIANGLES, 0, 6);
    };

    raf = requestAnimationFrame(render);
    return () => {
      cancelAnimationFrame(raf);
      gl.deleteBuffer(buf);
      gl.deleteProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
    };
  }, [layer, size]);

  return (
    <canvas
      ref={canvasRef}
      className={className}
      style={{ width: size, height: size }}
    />
  );
};
