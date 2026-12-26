// Draws one frame of the scene with WebGL2: the screen and the backdrop, the columns over them,
// then the lens. Holds everything on the GPU and nothing about time; scene.ts decides when.
import { ease, type Pose, type Vec3 } from "./camera";
import { column, columnFragment, columnVertex } from "./field";
import { finish } from "./lens";
import { panel, quad } from "./screen";

/** The artwork sheet: six covers, three across, each this many pixels. */
export const SLOTS = 6;
export const COVER = 480;

/** What the scene is drawn from, loaded and decoded (assets.ts). */
export type Assets = {
  project: ImageBitmap;
  tray: ImageBitmap;
  covers: ImageBitmap[];
  /** Four numbers a column (field.ts). */
  cells: Float32Array<ArrayBuffer>;
};

/** The song's light: how much of each cover shows (a song change crosses two), its ground, its
 *  colour and its highlight. */
export type Palette = { weights: number[]; tone: Vec3; dye: Vec3; glaze: Vec3 };

export type Frame = { pose: Pose; width: number; height: number; size: number; light: number; levels: number[]; palette: Palette };

export type Renderer = {
  draw(frame: Frame): void;
  /** Marks what was asked for so far. What it gives says whether all of it has been drawn. */
  fence(): () => boolean;
  dispose(): void;
};

type Uniforms = Record<string, number | number[]>;

/** The canvas's pixels for a frame of `w` by `h` CSS px: sharp on a phone, a little over one to
 *  one on a desktop, and never more than 4.4 million. `share` of its sides on a machine that
 *  can't draw all of it in time (pace.ts). */
export function bufferSize(w: number, h: number, dpr: number, share = 1): [number, number] {
  const ratio = Math.min(Math.max(dpr, w < 790 ? 2 : 1.32), 2, Math.sqrt(4.4e6 / (w * h))) * share;
  return [Math.round(w * ratio), Math.round(h * ratio)];
}

/** Compiles a program without waiting for it: `ready()` waits, off the main thread where the
 *  browser can, and gives the function that selects it and sets its uniforms. */
function program(gl: WebGL2RenderingContext, vertex: string, fragment: string) {
  const made = gl.createProgram();
  const shaders = ([[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const).map(([type, source]) => {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(made, shader);
    gl.deleteShader(shader);
    return shader;
  });
  gl.linkProgram(made);

  const places = new Map<string, WebGLUniformLocation | null>();
  const place = (name: string) => {
    if (!places.has(name)) places.set(name, gl.getUniformLocation(made, name));
    return places.get(name)!;
  };
  function use(values: Uniforms, textures?: Record<string, number>) {
    gl.useProgram(made);
    for (const [name, v] of Object.entries(values)) {
      const at = place(name);
      if (!at) continue;
      if (typeof v === "number") gl.uniform1f(at, v);
      else if (v.length === 2) gl.uniform2fv(at, v);
      else if (v.length === 3) gl.uniform3fv(at, v);
      else gl.uniform1fv(at, v);
    }
    if (textures) for (const [name, unit] of Object.entries(textures)) gl.uniform1i(place(name), unit);
  }
  async function ready() {
    const parallel = gl.getExtension("KHR_parallel_shader_compile");
    while (parallel && !gl.isContextLost() && !gl.getProgramParameter(made, parallel.COMPLETION_STATUS_KHR)) {
      await new Promise((done) => setTimeout(done, 8));
    }
    if (!gl.getProgramParameter(made, gl.LINK_STATUS)) {
      throw new Error([gl.getProgramInfoLog(made), ...shaders.map((s) => gl.getShaderInfoLog(s))].filter(Boolean).join("\n") || "The scene's shaders didn't link");
    }
    return use;
  }
  return { ready, dispose: () => gl.deleteProgram(made) };
}

/** Builds the renderer. Compiling starts at once, while `loading` brings the assets. */
export async function createRenderer(gl: WebGL2RenderingContext, loading: Promise<Assets>): Promise<Renderer> {
  const programs = [program(gl, quad, panel), program(gl, columnVertex, columnFragment), program(gl, quad, finish)];
  const textures: WebGLTexture[] = [];
  const buffers: WebGLBuffer[] = [];
  const vao = gl.createVertexArray();
  const target = gl.createFramebuffer();
  const depth = gl.createRenderbuffer();
  function dispose() {
    // A deleted program stays alive while it is current.
    gl.useProgram(null);
    for (const p of programs) p.dispose();
    for (const t of textures) gl.deleteTexture(t);
    for (const b of buffers) gl.deleteBuffer(b);
    gl.deleteVertexArray(vao);
    gl.deleteFramebuffer(target);
    gl.deleteRenderbuffer(depth);
  }

  function texture(unit: number) {
    const made = gl.createTexture();
    textures.push(made);
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, made);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    return made;
  }
  function upload(type: GLenum, values: Float32Array<ArrayBuffer> | Uint16Array<ArrayBuffer>) {
    const made = gl.createBuffer();
    buffers.push(made);
    gl.bindBuffer(type, made);
    gl.bufferData(type, values, gl.STATIC_DRAW);
  }

  try {
    const assets = await loading;
    const [screen, columns, lens] = await Promise.all(programs.map((p) => p.ready()));

    // Each large picture in a task of its own, so the page gets a turn between them.
    const turn = () => new Promise((done) => setTimeout(done));
    for (const [unit, plate] of [assets.project, assets.tray].entries()) {
      texture(unit);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, plate);
      gl.generateMipmap(gl.TEXTURE_2D);
      plate.close();
      await turn();
    }
    texture(3);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, COVER * 3, COVER * 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    for (const [i, cover] of assets.covers.entries()) {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, (i % 3) * COVER, Math.floor(i / 3) * COVER, gl.RGBA, gl.UNSIGNED_BYTE, cover);
      cover.close();
    }
    gl.generateMipmap(gl.TEXTURE_2D);
    // The frame's texture is made last, so its unit stays the active one: resizing and the
    // mipmaps of every frame rely on that.
    const frame = texture(2);

    const { vertices, indices } = column();
    gl.bindVertexArray(vao);
    upload(gl.ARRAY_BUFFER, vertices);
    upload(gl.ELEMENT_ARRAY_BUFFER, indices);
    for (const i of [0, 1]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, 12 * i);
    }
    upload(gl.ARRAY_BUFFER, assets.cells);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 4, gl.FLOAT, false, 0, 0);
    gl.vertexAttribDivisor(2, 1);

    // Bind fixed sampler units once per program.
    screen({}, { project: 0, tray: 1, sleeves: 3 });
    columns({}, { sleeves: 3 });
    lens({}, { frame: 2 });

    let sized = "";
    function resize(width: number, height: number, share: number) {
      const [w, h] = bufferSize(width, height, devicePixelRatio, share);
      if (sized === `${w} ${h}`) return;
      gl.canvas.width = w;
      gl.canvas.height = h;
      gl.viewport(0, 0, w, h);
      gl.bindFramebuffer(gl.FRAMEBUFFER, target);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, frame, 0);
      gl.bindRenderbuffer(gl.RENDERBUFFER, depth);
      gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
      sized = `${w} ${h}`;
    }
    const plane = () => {
      gl.bindVertexArray(null);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };

    function draw({ pose, width, height, size, light, levels, palette }: Frame) {
      resize(width, height, size);
      const values: Uniforms = { ...pose, ...palette, beat: levels[4], day: light, share: size, size: [gl.canvas.width, gl.canvas.height] };
      const hasColumns = pose.dive > 0.15 && pose.land < 0.83;
      gl.bindFramebuffer(gl.FRAMEBUFFER, target);
      if (hasColumns) gl.clear(gl.DEPTH_BUFFER_BIT);
      screen(values);
      plane();
      if (hasColumns) {
        gl.enable(gl.DEPTH_TEST);
        gl.enable(gl.CULL_FACE);
        // The screen draws the same grid, so the columns can fade in over their own flat
        // picture while the first row starts to rise.
        const reveal = ease(0.15, 0.43, pose.dive);
        if (reveal < 1) {
          gl.enable(gl.BLEND);
          gl.blendColor(0, 0, 0, reveal);
          gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
        }
        columns({ ...values, energy: levels });
        gl.bindVertexArray(vao);
        gl.drawElementsInstanced(gl.TRIANGLES, indices.length, gl.UNSIGNED_SHORT, 0, assets.cells.length / 4);
        gl.disable(gl.BLEND);
        gl.disable(gl.CULL_FACE);
        gl.disable(gl.DEPTH_TEST);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.generateMipmap(gl.TEXTURE_2D);
      lens(values);
      plane();
    }
    function fence() {
      const mark = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
      return () => {
        if (mark && !gl.isContextLost() && gl.clientWaitSync(mark, gl.SYNC_FLUSH_COMMANDS_BIT, 0) === gl.TIMEOUT_EXPIRED) return false;
        gl.deleteSync(mark);
        return true;
      };
    }
    return { draw, fence, dispose };
  } catch (error) {
    dispose();
    throw error;
  }
}
