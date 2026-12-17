// Listen together's relay. One Durable Object per room passes the room's state between the
// featherplay apps in it: the song, its position, playing or paused, the host's room settings
// and the display names typed in the apps. No audio passes through it, nothing about an
// account, and nothing is logged. A room's storage is deleted when the room ends.
//
// GET /v1/rooms/new?protocol=1&name=...          a new room, its creator the host (WebSocket)
// GET /v1/rooms/<CODE>?protocol=1&name=...       join a room (WebSocket)
// GET /v1/rooms/<CODE>?protocol=1&token=...      the host coming back after a lost connection
// GET /v1/rooms/<CODE>/peek?protocol=1           the host's name and the head count, so the
//                                                app can ask "Join Ana's room?" first
//
// Messages are JSON text with a `type` (crates/integrations/src/together.rs has the same
// protocol in Rust). The relay trusts no client: every field is checked, a guest's messages
// are dropped unless the room lets guests control, and anything unknown is dropped. The
// keep-alive text `ping` is answered `pong` by the runtime without waking the room.

import { DurableObject } from "cloudflare:workers";

export const PROTOCOL = 1;
/** People in a room at most. */
export const MAX_MEMBERS = 10;
/** The largest message taken, and the largest `state` (it carries the host's Up next). */
export const MAX_MESSAGE = 1024;
export const MAX_STATE = 2048;
/** Songs of the host's Up next a state carries at most. */
export const UP_NEXT = 5;
/** How long a room waits for its host to come back before it ends. */
export const HOST_GRACE_MS = 120_000;
/** How long an empty room lasts, for someone reconnecting. */
export const EMPTY_GRACE_MS = 120_000;
/** A room whose host sent nothing for this long ends. */
export const IDLE_MS = 3 * 3600_000;
/** Messages per socket and per room each second; past them they're dropped. */
export const WINDOW_MS = 1000;
export const PER_SOCKET = 4;
export const PER_ROOM = 20;
/** Windows overrun before a socket is closed. */
export const STRIKES = 5;
/** A display name's length at most, in characters. */
export const NAME_MAX = 24;
/** How long an address that tried too many wrong codes is turned away. */
const BLOCK_S = 600;

/** No I, L or O, no 0 or 1: they read as one another. */
export const LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ";
export const DIGITS = "23456789";

export function newCode(): string {
  const pick = (set: string) => {
    // Rejection sampling: no letter comes up more often than another.
    const limit = 256 - (256 % set.length);
    for (;;) {
      const [b] = crypto.getRandomValues(new Uint8Array(1));
      if (b < limit) return set[b % set.length];
    }
  };
  let code = "";
  for (let i = 0; i < 4; i++) code += pick(LETTERS);
  code += "-";
  for (let i = 0; i < 4; i++) code += pick(DIGITS);
  return code;
}

/** `ABCD-2345` from what the path holds (any case, with or without the dash), or null. */
export function normalizeCode(raw: string): string | null {
  const s = raw.toUpperCase().replace(/-/g, "");
  const re = new RegExp(`^[${LETTERS}]{4}[${DIGITS}]{4}$`);
  return re.test(s) ? `${s.slice(0, 4)}-${s.slice(4)}` : null;
}

/**
 * A display name as typed: control, format (bidi overrides, zero-width), private-use and
 * unassigned characters dropped, spaces folded, trimmed, `NAME_MAX` characters at most.
 * The same rule as `clean_name` in the app.
 */
export function cleanName(raw: string | null): string {
  const s = (raw ?? "")
    .replace(/\p{C}/gu, "")
    .replace(/\s+/gu, " ")
    .trim();
  return [...s].slice(0, NAME_MAX).join("").trim();
}

/** A YouTube video id: exactly 11 of `A-Z a-z 0-9 _ -`. */
export function isVideoId(v: unknown): v is string {
  return typeof v === "string" && /^[A-Za-z0-9_-]{11}$/.test(v);
}

function json(status: number, body: unknown): Response {
  return Response.json(body, { status });
}

async function sha256(text: string): Promise<string> {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** The cache entry that turns an address away after too many wrong codes (per location). */
function blockKey(ipHash: string): string {
  return `https://relay.invalid/blocked/${ipHash}`;
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    if (url.pathname === "/v1/health") return new Response("ok");
    const m = url.pathname.match(/^\/v1\/rooms\/([^/]+)(\/peek)?$/);
    if (!m) return json(404, { error: "not_found" });
    const peek = m[2] === "/peek";
    if (!peek && req.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
      return json(426, { error: "websocket_expected" });
    }
    if (url.searchParams.get("protocol") !== String(PROTOCOL)) {
      return json(426, { error: "protocol" });
    }
    // Per address: rooms made and rooms tried, and wrong codes. Only a hash of the address
    // is used, for the room's removed list and the block; local runs have no address.
    const ip = req.headers.get("CF-Connecting-IP");
    const ipHash = ip ? await sha256(`featherplay-relay:${ip}`) : "local";
    if (ip) {
      if (await caches.default.match(blockKey(ipHash))) {
        return json(429, { error: "rate_limited" });
      }
      const { success } = await env.OPEN_LIMIT.limit({ key: ipHash });
      if (!success) return json(429, { error: "rate_limited" });
    }
    const rooms = env.ROOMS as DurableObjectNamespace<Room>;
    if (m[1] === "new" && !peek) {
      for (let tries = 0; tries < 4; tries++) {
        const code = newCode();
        const res = await rooms.getByName(code).fetch(forRoom(req, code, "create", ipHash));
        if (res.status !== 409) return res;
      }
      return json(503, { error: "busy" });
    }
    const code = normalizeCode(decodeURIComponent(m[1]));
    const res = code
      ? await rooms.getByName(code).fetch(forRoom(req, code, peek ? "peek" : "join", ipHash))
      : json(404, { error: "no_room" });
    if (res.status === 404 && ip) {
      const { success } = await env.FAIL_LIMIT.limit({ key: ipHash });
      if (!success) {
        await caches.default.put(
          blockKey(ipHash),
          new Response("", { headers: { "Cache-Control": `max-age=${BLOCK_S}` } }),
        );
      }
    }
    return res;
  },
} satisfies ExportedHandler<Env>;

function forRoom(req: Request, code: string, op: string, ipHash: string): Request {
  const r = new Request(req);
  r.headers.set("x-room-code", code);
  r.headers.set("x-room-op", op);
  r.headers.set("x-room-client", ipHash);
  return r;
}

interface Settings {
  control: "host" | "everyone";
  skip_unplayable: boolean;
  /** No new joins. */
  locked: boolean;
}
interface Meta {
  code: string;
  hostToken: string;
  settings: Settings;
  /** The host's last state, and when it came (also the room's last activity). */
  state: Record<string, unknown> | null;
  stateAt: number;
  nextId: number;
  nextGuest: number;
  /** Hashes of the addresses the host removed: they can't come back to this room. */
  removed: string[];
}
/** Kept on each socket, through hibernation. */
interface Member {
  id: string;
  name: string;
  host: boolean;
  client: string;
  /** The socket's message window: its start and count, and windows overrun. */
  win: number;
  count: number;
  strikes: number;
}

function token(): string {
  const b = crypto.getRandomValues(new Uint8Array(18));
  return btoa(String.fromCharCode(...b)).replace(/[+/=]/g, "");
}

const COMMANDS = ["toggle", "next", "previous", "seek"];

export class Room extends DurableObject<Env> {
  /** The room's message window; in memory, so it restarts after hibernation. */
  private roomWin = 0;
  private roomCount = 0;
  private ended = false;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  private meta(): Promise<Meta | undefined> {
    return this.ctx.storage.get<Meta>("meta");
  }

  private sockets(except?: WebSocket): WebSocket[] {
    return this.ctx.getWebSockets().filter((ws) => ws !== except);
  }

  private members(except?: WebSocket) {
    return this.sockets(except)
      .map((ws) => ws.deserializeAttachment() as Member)
      .sort((a, b) => Number(a.id.slice(1)) - Number(b.id.slice(1)))
      .map((m) => ({ id: m.id, name: m.name, host: m.host }));
  }

  private send(ws: WebSocket, msg: unknown) {
    try {
      ws.send(JSON.stringify(msg));
    } catch {
      // Closing already.
    }
  }

  private broadcast(msg: unknown, except?: WebSocket) {
    const text = JSON.stringify(msg);
    for (const ws of this.sockets(except)) {
      try {
        ws.send(text);
      } catch {
        // Closing already.
      }
    }
  }

  private host(except?: WebSocket): WebSocket | undefined {
    return this.sockets(except).find((ws) => (ws.deserializeAttachment() as Member).host);
  }

  async fetch(req: Request): Promise<Response> {
    const url = new URL(req.url);
    const op = req.headers.get("x-room-op");
    const code = req.headers.get("x-room-code") ?? "";
    const client = req.headers.get("x-room-client") ?? "local";
    let meta = await this.meta();
    if (op === "peek") {
      if (!meta) return json(404, { error: "no_room" });
      const host = this.members().find((m) => m.host);
      return json(200, {
        code: meta.code,
        host: host?.name ?? null,
        members: this.sockets().length,
        locked: meta.settings.locked,
      });
    }
    if (op === "create") {
      if (meta) return json(409, { error: "in_use" });
      this.ended = false;
      meta = {
        code,
        hostToken: token(),
        settings: { control: "host", skip_unplayable: false, locked: false },
        state: null,
        stateAt: Date.now(),
        nextId: 1,
        nextGuest: 2,
        removed: [],
      };
    } else if (!meta) {
      return json(404, { error: "no_room" });
    }
    const asHost =
      op === "create" || (url.searchParams.get("token") === meta.hostToken && !this.host());
    if (!asHost) {
      if (meta.removed.includes(client)) return json(403, { error: "removed" });
      if (meta.settings.locked) return json(403, { error: "locked" });
      if (this.sockets().length >= MAX_MEMBERS) return json(403, { error: "full" });
    }
    const id = `m${meta.nextId++}`;
    let name = cleanName(url.searchParams.get("name"));
    if (!name) name = asHost ? "Host" : `Guest ${meta.nextGuest++}`;
    await this.ctx.storage.put("meta", meta);
    // A host here: no wait for one; the idle check is the only alarm.
    if (asHost) await this.ctx.storage.setAlarm(meta.stateAt + IDLE_MS);

    const pair = new WebSocketPair();
    const [client_, server] = [pair[0], pair[1]];
    this.ctx.acceptWebSocket(server);
    const member: Member = { id, name, host: asHost, client, win: 0, count: 0, strikes: 0 };
    server.serializeAttachment(member);
    this.send(server, {
      type: "welcome",
      protocol: PROTOCOL,
      code: meta.code,
      you: id,
      host_token: asHost ? meta.hostToken : undefined,
      members: this.members(),
      settings: meta.settings,
      state: meta.state ? { ...meta.state, age_ms: Date.now() - meta.stateAt } : null,
    });
    this.broadcast({ type: "members", members: this.members() }, server);
    return new Response(null, { status: 101, webSocket: client_ });
  }

  async webSocketMessage(ws: WebSocket, raw: string | ArrayBuffer) {
    const me = ws.deserializeAttachment() as Member;
    const now = Date.now();
    if (now - me.win >= WINDOW_MS) {
      me.win = now;
      me.count = 0;
    }
    me.count++;
    if (now - this.roomWin >= WINDOW_MS) {
      this.roomWin = now;
      this.roomCount = 0;
    }
    this.roomCount++;
    if (me.count > PER_SOCKET || this.roomCount > PER_ROOM) {
      // Told once per window; closed after `STRIKES` windows.
      if (me.count === PER_SOCKET + 1 || this.roomCount === PER_ROOM + 1) {
        me.strikes++;
        this.send(ws, { type: "error", code: "rate_limited" });
      }
      ws.serializeAttachment(me);
      if (me.strikes >= STRIKES) ws.close(1008, "rate_limited");
      return;
    }
    ws.serializeAttachment(me);
    if (typeof raw !== "string" || raw.length > MAX_STATE) {
      return this.send(ws, { type: "error", code: "bad_message" });
    }
    let msg: Record<string, unknown>;
    try {
      msg = JSON.parse(raw);
    } catch {
      return this.send(ws, { type: "error", code: "bad_message" });
    }
    if (typeof msg !== "object" || msg === null || Array.isArray(msg)) {
      return this.send(ws, { type: "error", code: "bad_message" });
    }
    if (msg.type !== "state" && raw.length > MAX_MESSAGE) {
      return this.send(ws, { type: "error", code: "bad_message" });
    }
    const meta = await this.meta();
    if (!meta) return;
    switch (msg.type) {
      case "state": {
        // A guest's playback is its own: dropped.
        if (!me.host) return;
        const state = playState(msg);
        if (!state) return this.send(ws, { type: "error", code: "bad_message" });
        meta.state = state;
        meta.stateAt = now;
        await this.ctx.storage.put("meta", meta);
        this.broadcast({ type: "state", ...state, age_ms: 0 }, ws);
        return;
      }
      case "settings": {
        if (!me.host) return;
        meta.settings = {
          control: msg.control === "everyone" ? "everyone" : "host",
          skip_unplayable: msg.skip_unplayable === true,
          locked: msg.locked === true,
        };
        await this.ctx.storage.put("meta", meta);
        this.broadcast({ type: "settings", ...meta.settings });
        return;
      }
      case "remove": {
        if (!me.host) return;
        const target = this.sockets(ws).find(
          (s) => (s.deserializeAttachment() as Member).id === msg.id,
        );
        if (!target) return;
        const them = target.deserializeAttachment() as Member;
        if (!meta.removed.includes(them.client)) meta.removed.push(them.client);
        await this.ctx.storage.put("meta", meta);
        this.send(target, { type: "ended", reason: "removed" });
        target.close(1000, "removed");
        return this.gone(target, them);
      }
      case "control": {
        // Guests' presses go to the host only when the host lets everyone control.
        if (me.host || meta.settings.control !== "everyone") return;
        if (typeof msg.action !== "string" || !COMMANDS.includes(msg.action)) return;
        const host = this.host();
        if (!host) return;
        const length = (meta.state?.track as { duration_ms?: number } | null)?.duration_ms;
        const position = msg.action === "seek" ? clampPosition(msg.position_ms, length) : null;
        if (msg.action === "seek" && position === null) return;
        this.send(host, {
          type: "control",
          from: me.id,
          action: msg.action,
          position_ms: position ?? undefined,
        });
        return;
      }
      case "cant_play": {
        if (me.host || !isVideoId(msg.track)) return;
        const host = this.host();
        if (host) this.send(host, { type: "cant_play", from: me.id, track: msg.track });
        return;
      }
      case "leave": {
        if (me.host) return this.end("host_left");
        ws.close(1000, "left");
        return this.gone(ws, me);
      }
      default:
        // Unknown types are dropped.
        return;
    }
  }

  async webSocketClose(ws: WebSocket) {
    if (this.ended) return;
    await this.gone(ws, ws.deserializeAttachment() as Member);
  }

  async webSocketError(ws: WebSocket) {
    if (this.ended) return;
    await this.gone(ws, ws.deserializeAttachment() as Member);
  }

  /** `ws` (`me`) left or dropped: tell the others, and wait for a host or the empty room. */
  private async gone(ws: WebSocket, me: Member) {
    const rest = this.sockets(ws);
    if (rest.length === 0) {
      await this.ctx.storage.setAlarm(Date.now() + EMPTY_GRACE_MS);
      return;
    }
    this.broadcast({ type: "members", members: this.members(ws) }, ws);
    if (me.host && !this.host(ws)) {
      this.broadcast({ type: "host_away" }, ws);
      await this.ctx.storage.setAlarm(Date.now() + HOST_GRACE_MS);
    }
  }

  /** The room is over: everyone is told, the sockets close, and the room is forgotten. */
  private async end(reason: string) {
    this.ended = true;
    this.broadcast({ type: "ended", reason });
    for (const ws of this.sockets()) {
      try {
        ws.close(1000, "ended");
      } catch {
        // Closed already.
      }
    }
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
  }

  async alarm() {
    const meta = await this.meta();
    if (!meta) return;
    if (this.sockets().length === 0) {
      await this.ctx.storage.deleteAll();
    } else if (!this.host()) {
      await this.end("host_gone");
    } else if (Date.now() - meta.stateAt >= IDLE_MS) {
      await this.end("idle");
    } else {
      await this.ctx.storage.setAlarm(meta.stateAt + IDLE_MS);
    }
  }
}

function count(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) && v >= 0 ? Math.floor(v) : null;
}

/** A position in the song: 0 up to its length (when known); null if it isn't a number. */
export function clampPosition(v: unknown, length?: number | null): number | null {
  if (typeof v !== "number" || !Number.isFinite(v)) return null;
  const p = Math.max(0, Math.floor(v));
  return typeof length === "number" ? Math.min(p, length) : p;
}

function str(v: unknown, max: number): string | null {
  return typeof v === "string" ? [...v.replace(/\p{C}/gu, "")].slice(0, max).join("") : null;
}

/** A track as the protocol has it, or null; long text cut, unknown fields dropped. */
export function track(v: unknown, covers: boolean): Record<string, unknown> | null {
  if (typeof v !== "object" || v === null) return null;
  const t = v as Record<string, unknown>;
  const title = str(t.title, 200);
  if (!isVideoId(t.id) || title === null) return null;
  const artists = Array.isArray(t.artists)
    ? t.artists
        .map((a) => str(a, 100))
        .filter((a) => a !== null)
        .slice(0, 4)
    : [];
  const out: Record<string, unknown> = { id: t.id, title, artists };
  const album = str(t.album, 200);
  if (album !== null) out.album = album;
  const duration = count(t.duration_ms);
  if (duration !== null && duration <= 24 * 3600_000) out.duration_ms = duration;
  // Covers come from YouTube's image hosts only, as https links.
  const thumbnail = covers ? str(t.thumbnail, 400) : null;
  if (thumbnail && /^https:\/\/[a-z0-9.-]*(ytimg\.com|googleusercontent\.com)\//.test(thumbnail)) {
    out.thumbnail = thumbnail;
  }
  return out;
}

/** The host's state as the protocol has it, or null. */
export function playState(msg: Record<string, unknown>): Record<string, unknown> | null {
  const t = msg.track === null || msg.track === undefined ? null : track(msg.track, true);
  if (msg.track && !t) return null;
  const upNext = Array.isArray(msg.up_next)
    ? msg.up_next
        .slice(0, UP_NEXT)
        .map((u) => track(u, false))
        .filter((u) => u !== null)
    : [];
  return {
    track: t,
    position_ms: clampPosition(msg.position_ms, t?.duration_ms as number | undefined) ?? 0,
    playing: msg.playing === true,
    up_next: upNext,
  };
}
