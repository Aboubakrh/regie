/** Dessine une image avec son cadrage, ses effets et ses couleurs : mêmes formules que `infrastructure/picture.rs`. */
import type { Doses, Window } from "../../domain/picture";
import type { Key } from "../../domain/types";

/** Points par côté d'une table de couleurs, comme `grade::SIDE`. */
const SIDE = 33;

export interface Scene {
  view: Window;
  /** Autour de l'image : un fond uni, sa copie floue, ou rien. */
  around: "plain" | "blur" | "none";
  doses: Doses;
  table: ArrayBuffer | null;
  key: Key;
  /** Secondes depuis le début du plan. */
  time: number;
}

const VERTEX = `#version 300 es
uniform float turn;
out vec2 uv;
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  uv = p * 0.5 + 0.5;
  gl_Position = vec4(p.x, p.y * turn, 0.0, 1.0);
}`;

const FRAME = `#version 300 es
precision highp float;
in vec2 uv; out vec4 color;
uniform sampler2D image, behind;
uniform vec4 view;
uniform vec2 cell, move;
uniform float zoom, flip, mirror;
uniform int around, key;
void main() {
  vec2 p = uv;
  if (cell.x > 0.0) p = (floor(p / cell) + 0.5) * cell;
  p = 0.5 + (p - 0.5) / zoom + move;
  if (mirror > 0.5 && p.x > 0.5) p.x = 1.0 - p.x;
  if (flip > 0.5) p.x = 1.0 - p.x;
  vec2 at = view.xy + p * view.zw;
  if (any(lessThan(at, vec2(0.0))) || any(greaterThan(at, vec2(1.0)))) {
    color = around == 1 ? vec4(texture(behind, p).rgb - 0.08, 1.0) : around == 0 ? vec4(0.106, 0.11, 0.118, 1.0) : vec4(0.0);
    return;
  }
  vec3 c = texture(image, at).rgb;
  float alpha = 1.0;
  if (key > 0) {
    vec3 wanted = key == 1 ? vec3(0.0, 0.816, 0.188) : vec3(0.063, 0.251, 0.878);
    mat2x3 chroma = mat2x3(vec3(-0.148, -0.291, 0.439), vec3(0.439, -0.368, -0.071));
    alpha = clamp((length((c - wanted) * chroma) / 1.4142 - 0.15) / 0.06, 0.0, 1.0);
    if (key == 1) c.g = min(c.g, (c.r + c.b) * 0.5);
    else c.b = min(c.b, (c.r + c.g) * 0.5);
  }
  color = vec4(c, alpha);
}`;

const BLUR = `#version 300 es
precision highp float;
in vec2 uv; out vec4 color;
uniform sampler2D image;
uniform vec2 stride;
uniform float sigma;
void main() {
  float gap = max(1.0, sigma / 4.0);
  vec4 sum = vec4(0.0); float weights = 0.0;
  for (int i = -12; i <= 12; i++) {
    float x = float(i) * gap;
    float w = exp(-0.5 * x * x / (sigma * sigma));
    sum += texture(image, uv + stride * x) * w; weights += w;
  }
  color = sum / weights;
}`;

const FINISH = `#version 300 es
precision highp float;
precision highp sampler3D;
in vec2 uv; out vec4 color;
uniform sampler2D image, soft;
uniform sampler3D table;
uniform vec2 size;
uniform float unit, t, withTable, seed;
uniform float glow, sharpen, rgb, glitch, flicker, vignette, grain, scan, flash, bars;
vec4 near(vec2 p) {
  vec4 c = texture(image, p);
  if (sharpen > 0.0) {
    vec2 d = max(1.0, 1.4 * unit) / size;
    vec3 round = texture(image, p + vec2(d.x, 0)).rgb + texture(image, p - vec2(d.x, 0)).rgb + texture(image, p + vec2(0, d.y)).rgb + texture(image, p - vec2(0, d.y)).rgb;
    c.rgb = clamp(c.rgb + 1.5 * sharpen * (c.rgb - round / 4.0), 0.0, 1.0);
  }
  if (glow > 0.0) c.rgb = mix(c.rgb, 1.0 - (1.0 - c.rgb) * (1.0 - texture(soft, p).rgb), 0.7 * glow);
  return c;
}
float noise(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
void main() {
  vec2 p = uv;
  float beat = mod(t, 1.4), shift = rgb * 16.0 * unit / size.x;
  if (glitch > 0.0) {
    if (beat < 0.24) shift += glitch * 28.0 * unit / size.x;
    float push = beat < 0.14 && p.y >= 0.2 && p.y < 0.32 ? 0.09 * glitch : 0.0;
    if (beat >= 0.08 && beat < 0.24 && p.y >= 0.55 && p.y < 0.63) push = -0.12 * glitch;
    if (p.x - push >= 0.0 && p.x - push <= 1.0) p.x -= push;
  }
  vec4 c = near(p);
  if (shift > 0.0) { c.r = near(p + vec2(shift, 0)).r; c.b = near(p - vec2(shift, 0)).b; }
  vec3 v = clamp(c.rgb, 0.0, 1.0);
  if (withTable > 0.5) v = texture(table, v * ${SIDE - 1}.0 / ${SIDE}.0 + 0.5 / ${SIDE}.0).rgb;
  v += 0.03 * flicker * (sin(t * 43.0) + sin(t * 71.0));
  if (vignette > 0.0) v *= pow(max(0.0, cos(1.1 * vignette * length((uv - 0.5) * size) / length(size * 0.5))), 4.0);
  if (grain > 0.0) {
    vec2 q = floor(uv * size) + seed;
    v += (noise(q) + noise(q + 7.1) + noise(q + 13.7) - 1.5) * 0.17 * grain;
  }
  if (scan > 0.0) {
    float period = max(3.0, 6.0 * unit);
    if (mod(uv.y * size.y, period) < period * 0.5) v *= 1.0 - 0.55 * scan;
  }
  if (flash > 0.0) v = mix(vec3(1.0), v, clamp(t / (0.15 + 0.6 * flash), 0.0, 1.0));
  if (uv.y < 0.16 * bars || uv.y > 1.0 - 0.16 * bars) v = vec3(0.0);
  color = vec4(clamp(v, 0.0, 1.0) * c.a, c.a);
}`;

interface Program {
  use: () => void;
  at: (name: string) => WebGLUniformLocation | null;
}
interface Target {
  texture: WebGLTexture;
  frame: WebGLFramebuffer;
  w: number;
  h: number;
}

export class Painter {
  private gl: WebGL2RenderingContext;
  private programs: { frame: Program; blur: Program; finish: Program };
  private image: WebGLTexture;
  private table: WebGLTexture;
  private loaded: ArrayBuffer | null = null;
  private targets = new Map<string, Target>();
  private glance: WebGLFramebuffer;
  private point = new Uint8Array(4);

  /** Le dessin se fait à l'écart. */
  private canvas = document.createElement("canvas");
  private screen: CanvasRenderingContext2D;

  /** `shown` ne reçoit que des images finies : WebKit affiche parfois un canevas WebGL avant la fin de son dessin. */
  constructor(private shown: HTMLCanvasElement) {
    const screen = shown.getContext("2d");
    if (!screen) throw new Error("Canevas absent");
    this.screen = screen;
    const gl = this.canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false });
    if (!gl) throw new Error("WebGL2 absent");
    this.gl = gl;
    gl.bindVertexArray(gl.createVertexArray());
    this.programs = { frame: this.compile(FRAME), blur: this.compile(BLUR), finish: this.compile(FINISH) };
    this.glance = gl.createFramebuffer();
    this.image = this.texture();
    // Une capture d'écran réduite reste lisible : la carte prépare des versions plus petites.
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    this.table = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_3D, this.table);
    for (const [name, value] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_R, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_3D, name, value);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA8, 1, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
  }

  private compile(source: string): Program {
    const gl = this.gl;
    const program = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, source]] as const) {
      const shader = gl.createShader(kind)!;
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "shader");
    const places = new Map<string, WebGLUniformLocation | null>();
    return {
      use: () => gl.useProgram(program),
      at: (name) => {
        if (!places.has(name)) places.set(name, gl.getUniformLocation(program, name));
        return places.get(name)!;
      },
    };
  }

  private texture(): WebGLTexture {
    const gl = this.gl;
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return texture;
  }

  /** Image intermédiaire, refaite seulement si sa taille change. */
  private target(name: string, w: number, h: number): Target {
    const gl = this.gl;
    const known = this.targets.get(name);
    if (known && known.w === w && known.h === h) return known;
    // Une place à part : dessiner dans une image encore branchée en lecture est refusé.
    gl.activeTexture(gl.TEXTURE3);
    const target = known ?? { texture: this.texture(), frame: gl.createFramebuffer(), w, h };
    Object.assign(target, { w, h });
    gl.bindTexture(gl.TEXTURE_2D, target.texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target.texture, 0);
    this.targets.set(name, target);
    return target;
  }

  /** `null` dessine sur le canevas. */
  private into(target: Target | null, program: Program) {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, target?.frame ?? null);
    gl.viewport(0, 0, target?.w ?? this.canvas.width, target?.h ?? this.canvas.height);
    // La première ligne d'une image intermédiaire est en haut, celle du canevas en bas.
    gl.uniform1f(program.at("turn"), target ? 1 : -1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  private bind(unit: number, texture: WebGLTexture) {
    this.gl.activeTexture(this.gl.TEXTURE0 + unit);
    this.gl.bindTexture(this.gl.TEXTURE_2D, texture);
  }

  /** Flou de l'image `from`, rangé dans `into`. */
  private blur(from: Target, into: Target, sigma: number) {
    const gl = this.gl;
    const { blur } = this.programs;
    const half = this.target(`${into.w}x${into.h}`, into.w, into.h);
    blur.use();
    gl.uniform1i(blur.at("image"), 0);
    gl.uniform1f(blur.at("sigma"), Math.max(0.3, sigma));
    this.bind(0, from.texture);
    gl.uniform2f(blur.at("stride"), 1 / into.w, 0);
    this.into(half, blur);
    this.bind(0, half.texture);
    gl.uniform2f(blur.at("stride"), 0, 1 / into.h);
    this.into(into, blur);
  }

  private frame({ view, around, key, doses: d, time: t }: Scene, target: Target) {
    const gl = this.gl;
    const { frame } = this.programs;
    frame.use();
    gl.uniform1i(frame.at("image"), 0);
    gl.uniform1i(frame.at("behind"), 1);
    gl.uniform4f(frame.at("view"), view.x, view.y, view.w, view.h);
    const cell = ((4 + 44 * d.pixel) * Math.min(target.w, target.h)) / 1080;
    const few = (side: number) => 1 / Math.max(2, Math.round(side / cell));
    gl.uniform2f(frame.at("cell"), d.pixel > 0 ? few(target.w) : 0, few(target.h));
    gl.uniform1f(frame.at("zoom"), 1 + 0.06 * d.shake + 0.18 * d.pulse * (1 - (t % 0.5) / 0.5) ** 2);
    gl.uniform2f(frame.at("move"), 0.012 * d.shake * (Math.sin(t * 31) + Math.sin(t * 47 + 1)), 0.012 * d.shake * (Math.sin(t * 37 + 2) + Math.sin(t * 53)));
    gl.uniform1f(frame.at("flip"), d.flip);
    gl.uniform1f(frame.at("mirror"), d.mirror);
    gl.uniform1i(frame.at("around"), around === "none" ? 2 : around === "blur" ? 1 : 0);
    gl.uniform1i(frame.at("key"), key === "green" ? 1 : key === "blue" ? 2 : 0);
    this.into(target, frame);
  }

  /** Faux si la vidéo n'a pas encore donné son image : l'ancienne reste affichée. */
  draw(media: HTMLVideoElement | HTMLImageElement | HTMLCanvasElement, scene: Scene): boolean {
    const gl = this.gl;
    const { width: w, height: h } = this.shown;
    if (this.canvas.width !== w || this.canvas.height !== h) Object.assign(this.canvas, { width: w, height: h });
    const { doses: d, view } = scene;
    const unit = Math.min(w, h) / 1080;
    gl.disable(gl.BLEND);
    this.bind(0, this.image);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, media);
    if (media instanceof HTMLVideoElement && this.isEmpty()) return false;
    gl.generateMipmap(gl.TEXTURE_2D);
    if (scene.around === "blur") {
      const [sw, sh] = [Math.max(16, w >> 2), Math.max(16, h >> 2)];
      const back = this.target("fond", sw, sh);
      // La fenêtre entière devient celle qui remplit le cadre, au centre du fichier.
      const scale = Math.max(view.w, view.h) > 0 ? 1 / Math.max(view.w, view.h) : 1;
      const cover = { w: view.w * scale, h: view.h * scale };
      const plain: Scene = { ...scene, view: { x: (1 - cover.w) / 2, y: (1 - cover.h) / 2, ...cover }, around: "plain", key: "none", doses: { ...d, pixel: 0, shake: 0, pulse: 0, flip: 0, mirror: 0 } };
      this.frame(plain, back);
      this.blur(back, back, (Math.min(sw, sh) * 4) / 90);
      this.bind(1, back.texture);
      this.bind(0, this.image);
    } else {
      this.bind(1, this.image);
    }
    const base = this.target("base", w, h);
    this.frame(scene, base);
    if (d.blur > 0) this.blur(base, base, 30 * d.blur * unit);
    const soft = this.target("doux", Math.max(8, w >> 1), Math.max(8, h >> 1));
    if (d.glow > 0) this.blur(base, soft, 12 * unit);

    if (scene.table && scene.table !== this.loaded) {
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_3D, this.table);
      gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA8, SIDE, SIDE, SIDE, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(scene.table));
      this.loaded = scene.table;
    }
    const { finish } = this.programs;
    finish.use();
    this.bind(0, base.texture);
    this.bind(1, soft.texture);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_3D, this.table);
    gl.uniform1i(finish.at("image"), 0);
    gl.uniform1i(finish.at("soft"), 1);
    gl.uniform1i(finish.at("table"), 2);
    gl.uniform2f(finish.at("size"), w, h);
    const { glow, sharpen, rgb, glitch, flicker, vignette, grain, scan, flash, bars } = d;
    const values = { unit, t: scene.time, withTable: scene.table ? 1 : 0, seed: Math.floor(scene.time * 30) % 997, glow, sharpen, rgb, glitch, flicker, vignette, grain, scan, flash, bars };
    for (const [name, value] of Object.entries(values)) gl.uniform1f(finish.at(name), value);
    this.into(null, finish);
    // Sans cet envoi immédiat, WebKit garde chaque image en mémoire : plus de 300 Mo par seconde.
    gl.flush();
    this.screen.globalCompositeOperation = "copy";
    this.screen.drawImage(this.canvas, 0, 0);
    return true;
  }

  /** WebKit donne parfois une image vide pendant la lecture. Un point transparent la trahit. */
  private isEmpty(): boolean {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.glance);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.image, 0);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, this.point);
    return this.point[3] === 0;
  }

  /** Rend la mémoire tout de suite : le moteur web n'accepte que quelques dessins à la fois. */
  close() {
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
