// Listen together's relay. One Durable Object per room passes the room's state between the
// featherplay apps in it: the song, its position, playing or paused, the host's room settings
// and the display names typed in the apps. No audio passes through it, nothing about an
// account, and nothing is logged. A room's storage is deleted when the room ends.
//
// GET /v1/rooms/new?protocol=1&name=...          a new room, its creator the host (WebSocket)
// GET /v1/rooms/<CODE>?protocol=1&name=...       join a room (WebSocket)
// GET /v1/rooms/<CODE>?protocol=1&token=...      the host coming back after a lost connection,
//                                                or a guest with its member token
// GET /v1/rooms/<CODE>/peek?protocol=1           the host's name and the head count, so the
//                                                app can ask "Join Ana's room?" first
//
// Messages are JSON text with a `type` (crates/integrations/src/together.rs has the same
// protocol in Rust). The relay trusts no client: every field is checked, a guest's messages
// are dropped unless the room lets guests control, and anything unknown is dropped. The
// keep-alive text `ping` is answered `pong` by the runtime without waking the room.

import { DurableObject } from "cloudflare:workers";

import {
  PROTOCOL,
  MAX_MEMBERS,
  MAX_MESSAGE,
  MAX_STATE,
  HOST_GRACE_MS,
  EMPTY_GRACE_MS,
  IDLE_MS,
  WINDOW_MS,
  PER_SOCKET,
  PER_ROOM,
  STRIKES,
  FLOOD,
  BLOCK_S,
  DAY_MS,
  MAX_REMOVED,
  newCode,
  normalizeCode,
  cleanName,
  isVideoId,
  clampPosition,
  playState,
  isToken,
  addressKey,
} from "./rules";

function json(status: number, body: unknown): Response {
  return Response.json(body, { status });
}

async function sha256(text: string): Promise<string> {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** This isolate's copy of the day's salt (`Salt`), until the day ends. */
let salt: { day: number; value: string } | null = null;

/**
 * The key an address counts under for the limits and the block: a hash of the address (an
 * IPv6 address's /64) with the day's salt, so what's stored is never the address itself, and
 * the same address keeps its key only until the salt changes at 00:00 UTC.
 */
async function addressHash(env: Env, ip: string): Promise<string> {
  if (salt?.day !== Math.floor(Date.now() / DAY_MS)) {
    salt = await (env.SALT as DurableObjectNamespace<Salt>).getByName("salt").today();
  }
  return sha256(`${salt.value}:${addressKey(ip)}`);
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
    // Per address (an IPv6 address's /64): rooms made and rooms tried, and wrong codes. Only a
    // salted hash of the address is used, and only here (rooms never see it); local runs have
    // no address.
    const ip = req.headers.get("CF-Connecting-IP");
    const ipHash = ip ? await addressHash(env, ip) : "local";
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
        const res = await rooms.getByName(code).fetch(forRoom(req, code, "create"));
        if (res.status !== 409) return res;
      }
      return json(503, { error: "busy" });
    }
    const code = normalizeCode(decodeURIComponent(m[1]));
    const res = code
      ? await rooms.getByName(code).fetch(forRoom(req, code, peek ? "peek" : "join"))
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

function forRoom(req: Request, code: string, op: string): Request {
  const r = new Request(req);
  r.headers.set("x-room-code", code);
  r.headers.set("x-room-op", op);
  return r;
}

/**
 * The day's random salt for address hashes, one for the whole relay so the limits hold
 * within a day. A new day's first ask replaces it, so yesterday's is gone; it's never sent
 * anywhere but the relay's own isolates, and never logged.
 */
export class Salt extends DurableObject<Env> {
  async today(): Promise<{ day: number; value: string }> {
    const day = Math.floor(Date.now() / DAY_MS);
    const kept = await this.ctx.storage.get<{ day: number; value: string }>("salt");
    if (kept?.day === day) return kept;
    const bytes = crypto.getRandomValues(new Uint8Array(32));
    const fresh = { day, value: [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("") };
    await this.ctx.storage.put("salt", fresh);
    return fresh;
  }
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
  /** Member tokens of the people the host removed: their featherplay can't come back with
   *  them (a fresh join can, unless the room is locked). */
  removed: string[];
  /** Who reported the current song unplayable (member ids, one report each). */
  reports: { track: string; from: string[] } | null;
}
/** Kept on each socket, through hibernation. */
interface Member {
  id: string;
  name: string;
  host: boolean;
  /** The guest's member token (the host's is the room's host token). */
  token?: string;
  /** The socket's message window: its start and count, and windows overrun. */
  win: number;
  count: number;
  strikes: number;
  /** Taken over by the host's new connection: no longer in the room. */
  gone?: boolean;
}

/** A host or member token: 128 random bits, as hex. */
function token(): string {
  return [...crypto.getRandomValues(new Uint8Array(16))]
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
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
    return this.ctx
      .getWebSockets()
      .filter((ws) => ws !== except && !(ws.deserializeAttachment() as Member).gone);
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
        reports: null,
      };
    } else if (!meta) {
      return json(404, { error: "no_room" });
    }
    // The token brings the host back, also while its old connection still looks open (after
    // a network change the relay may not have heard it drop): the new one takes over.
    const given = url.searchParams.get("token");
    const tokenOk = op !== "create" && given === meta.hostToken;
    const asHost = op === "create" || tokenOk;
    // A guest keeps the member token it had in this room (a reconnect); anyone else gets one.
    const memberToken = asHost ? undefined : isToken(given) ? given : token();
    if (!asHost) {
      if (meta.removed.includes(memberToken!)) return json(403, { error: "removed" });
      if (meta.settings.locked) return json(403, { error: "locked" });
      if (this.sockets().length >= MAX_MEMBERS) return json(403, { error: "full" });
    }
    const id = `m${meta.nextId++}`;
    let name = cleanName(url.searchParams.get("name"));
    if (!name) name = asHost ? "Host" : `Guest ${meta.nextGuest++}`;
    await this.ctx.storage.put("meta", meta);
    // A host here: no wait for one; the idle check is the only alarm.
    if (asHost) await this.ctx.storage.setAlarm(meta.stateAt + IDLE_MS);
    const old = tokenOk ? this.host() : undefined;
    if (old) {
      old.serializeAttachment({ ...(old.deserializeAttachment() as Member), host: false, gone: true });
      try {
        old.close(1000, "replaced");
      } catch {
        // Closed already.
      }
    }

    const pair = new WebSocketPair();
    const [client_, server] = [pair[0], pair[1]];
    this.ctx.acceptWebSocket(server);
    const member: Member = {
      id,
      name,
      host: asHost,
      token: memberToken,
      win: 0,
      count: 0,
      strikes: 0,
    };
    server.serializeAttachment(member);
    this.send(server, {
      type: "welcome",
      protocol: PROTOCOL,
      code: meta.code,
      you: id,
      host_token: asHost ? meta.hostToken : undefined,
      member_token: memberToken,
      members: this.members(),
      settings: meta.settings,
      state: meta.state ? { ...meta.state, age_ms: Date.now() - meta.stateAt } : null,
      host_grace_ms: await this.hostGrace(asHost),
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
    if (me.count > FLOOD) {
      ws.serializeAttachment(me);
      return ws.close(1008, "rate_limited");
    }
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
        if (meta.reports && meta.reports.track !== (state.track as { id: string } | null)?.id) {
          meta.reports = null;
        }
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
        if (them.token && !meta.removed.includes(them.token)) {
          meta.removed = [...meta.removed, them.token].slice(-MAX_REMOVED);
          await this.ctx.storage.put("meta", meta);
        }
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
        // Counted per song, one report per guest, and only for the song playing now; the
        // host's featherplay skips when more than half of the guests can't play it, so one
        // guest can't skip songs for everyone.
        const current = (meta.state?.track as { id?: string } | null)?.id;
        if (me.host || !isVideoId(msg.track) || msg.track !== current) return;
        if (meta.reports?.track !== current) meta.reports = { track: current, from: [] };
        if (meta.reports.from.includes(me.id)) return;
        meta.reports.from.push(me.id);
        await this.ctx.storage.put("meta", meta);
        const host = this.host();
        if (!host) return;
        const guests = this.members().filter((m) => !m.host);
        const reports = guests.filter((m) => meta.reports!.from.includes(m.id)).length;
        this.send(host, {
          type: "cant_play",
          from: me.id,
          track: current,
          reports,
          guests: guests.length,
        });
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

  /** While no host is here: how long until the alarm ends the room (`host_gone`), in ms. */
  private async hostGrace(asHost: boolean): Promise<number | undefined> {
    if (asHost || this.host()) return undefined;
    const at = await this.ctx.storage.getAlarm();
    return at === null ? undefined : Math.max(0, at - Date.now());
  }

  /** `ws` (`me`) left or dropped: tell the others, and wait for a host or the empty room. */
  private async gone(ws: WebSocket, me: Member) {
    if (me.gone) return;
    const rest = this.sockets(ws);
    if (rest.length === 0) {
      await this.ctx.storage.setAlarm(Date.now() + EMPTY_GRACE_MS);
      return;
    }
    this.broadcast({ type: "members", members: this.members(ws) }, ws);
    if (me.host && !this.host(ws)) {
      this.broadcast({ type: "host_away", grace_ms: HOST_GRACE_MS }, ws);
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

