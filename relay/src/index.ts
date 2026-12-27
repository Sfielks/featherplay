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
  GUEST_GRACE_MS,
  EMPTY_GRACE_MS,
  IDLE_MS,
  WINDOW_MS,
  PER_SOCKET,
  PER_ROOM,
  STRIKES,
  STRIKE_SPAN_MS,
  FLOOD,
  BLOCK_S,
  DAY_MS,
  MAX_REMOVED,
  MAX_TOKENS,
  newCode,
  normalizeCode,
  cleanName,
  freeName,
  isVideoId,
  clampPosition,
  playState,
  isToken,
  addressKey,
  activeAt,
} from "./rules";

function json(status: number, body: unknown): Response {
  return Response.json(body, { status });
}

const ENCODER = new TextEncoder();

function hex(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i++) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

async function sha256(text: string): Promise<string> {
  const d = await crypto.subtle.digest("SHA-256", ENCODER.encode(text));
  return hex(new Uint8Array(d));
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
    // A browser names the page a request comes from; featherplay names none, and no page of
    // the project's talks to the relay. Before the limits: a page can't spend its visitors'.
    if (req.headers.has("Origin")) return json(403, { error: "origin" });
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
    // Broken percent-encoding is a wrong code like any other: a 404 that counts below.
    const code = normalizeCode(decoded(m[1]) ?? "");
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

/** `raw` percent-decoded, or null when its encoding is broken. */
function decoded(raw: string): string | null {
  try {
    return decodeURIComponent(raw);
  } catch {
    return null;
  }
}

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
    const fresh = { day, value: hex(bytes) };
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
  /** The host's name, which stays the host's while it's away. */
  hostName?: string;
  settings: Settings;
  /** The host's last state, and when it came (also the room's last activity). */
  state: Record<string, unknown> | null;
  stateAt: number;
  nextId: number;
  nextGuest: number;
  /** Member tokens of the people the host removed: their featherplay can't come back with
   *  them (a fresh join can, unless the room is locked). */
  removed: string[];
  /** Member tokens of the guests here and of those in `away`: they pass the lock. */
  tokens?: string[];
  /** When the connection of a guest not here dropped, by member token. It counts for
   *  `GUEST_GRACE_MS`; leaving, being removed or the host locking the room forgets it at
   *  once. */
  away?: Record<string, number>;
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
  /** Windows this socket overran itself, since `strikesAt` (kept across hibernation). */
  strikes: number;
  strikesAt?: number;
  /** No longer in the room: removed, left, or taken over by a new connection. */
  gone?: boolean;
}

/** A host or member token: 128 random bits, as hex. */
function token(): string {
  return hex(crypto.getRandomValues(new Uint8Array(16)));
}

const COMMANDS = ["toggle", "next", "previous", "seek"];

export class Room extends DurableObject<Env> {
  /** The room's message window; in memory, so it restarts after hibernation. */
  private roomWin = 0;
  private roomCount = 0;
  /** Per-socket 1 s rate window in memory, avoiding `serializeAttachment` on normal messages. */
  private windows = new WeakMap<WebSocket, { win: number; count: number }>();
  /** Cached room metadata while awake; `undefined` until loaded, `null` when absent. */
  private cachedMeta: Meta | null | undefined;
  private ended = false;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  private async meta(): Promise<Meta | undefined> {
    if (this.cachedMeta !== undefined) return this.cachedMeta ?? undefined;
    const loaded = await this.ctx.storage.get<Meta>("meta");
    this.cachedMeta = loaded ?? null;
    if (loaded) await this.findUnheard(loaded);
    return loaded;
  }

  /** A relay update or a restart drops connections without telling the room: a guest found
   *  gone when the room wakes gets the whole grace from now, and a guest here is known. */
  private async findUnheard(meta: Meta) {
    const live = this.liveSockets();
    // A missing host may have left the hours-long idle alarm behind. Keep any shorter
    // wait already under way, including across another restart.
    if (!live.some((s) => s.member.host)) {
      const alarm = await this.ctx.storage.getAlarm();
      const deadline = Date.now() + HOST_GRACE_MS;
      if (alarm !== null && alarm > deadline) await this.ctx.storage.setAlarm(deadline);
    }
    const here = live.flatMap((s) => s.member.token ?? []);
    const known = meta.tokens ?? [];
    const unheard = known.filter((t) => !here.includes(t) && meta.away?.[t] === undefined);
    const missing = here.filter((t) => !known.includes(t));
    if (unheard.length + missing.length === 0) return;
    const now = Date.now();
    meta.tokens = [...known, ...missing];
    meta.away = { ...meta.away, ...Object.fromEntries(unheard.map((t) => [t, now])) };
    await this.saveMeta(meta);
  }

  /** Whether `token` is a dropped guest's, still within its grace. */
  private inGrace(meta: Meta, token: string): boolean {
    const at = meta.away?.[token];
    return at !== undefined && Date.now() - at < GUEST_GRACE_MS;
  }

  /** The room forgets `token`. */
  private forget(meta: Meta, token: string) {
    meta.tokens = meta.tokens?.filter((t) => t !== token);
    delete meta.away?.[token];
  }

  /** The room forgets every guest who has dropped: only the people here keep a way back. */
  private forgetAway(meta: Meta) {
    for (const t of Object.keys(meta.away ?? {})) this.forget(meta, t);
  }

  /** `token`'s connection dropped: its grace starts. Those past theirs, and the oldest past
   *  `MAX_TOKENS`, are forgotten. */
  private dropped(meta: Meta, token: string) {
    meta.away = { ...meta.away, [token]: Date.now() };
    const newest = Object.keys(meta.away).sort((a, b) => meta.away![b] - meta.away![a]);
    newest.forEach((t, i) => {
      if (i >= MAX_TOKENS || !this.inGrace(meta, t)) this.forget(meta, t);
    });
  }

  private saveMeta(meta: Meta): Promise<void> {
    this.cachedMeta = meta;
    return this.ctx.storage.put("meta", meta);
  }

  private liveSockets(except?: WebSocket): Array<{ ws: WebSocket; member: Member }> {
    const live: Array<{ ws: WebSocket; member: Member }> = [];
    for (const ws of this.ctx.getWebSockets()) {
      if (ws === except) continue;
      const member = ws.deserializeAttachment() as Member;
      if (!member.gone) live.push({ ws, member });
    }
    return live;
  }

  private memberList(live: Array<{ member: Member }>) {
    return live
      .map((s) => s.member)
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

  private broadcastTo(live: Array<{ ws: WebSocket }>, msg: unknown) {
    if (live.length === 0) return;
    const text = JSON.stringify(msg);
    for (const { ws } of live) {
      try {
        ws.send(text);
      } catch {
        // Closing already.
      }
    }
  }

  private broadcast(msg: unknown, except?: WebSocket) {
    this.broadcastTo(this.liveSockets(except), msg);
  }

  private host(except?: WebSocket): WebSocket | undefined {
    return this.liveSockets(except).find((s) => s.member.host)?.ws;
  }

  async fetch(req: Request): Promise<Response> {
    const url = new URL(req.url);
    const op = req.headers.get("x-room-op");
    const code = req.headers.get("x-room-code") ?? "";
    let meta = await this.meta();
    if (op === "peek") {
      if (!meta) return json(404, { error: "no_room" });
      const live = this.liveSockets();
      const host = live.find((s) => s.member.host)?.member;
      return json(200, {
        code: meta.code,
        host: host?.name ?? null,
        members: live.length,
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
    // a network change the relay may not have heard it drop): the new one takes over. A
    // guest's member token does the same for the guest.
    const given = url.searchParams.get("token");
    const tokenOk = op !== "create" && given === meta.hostToken;
    const asHost = op === "create" || tokenOk;
    const existing = op === "create" ? [] : this.liveSockets();
    // A guest coming back takes its own place: its old connection, if that still looks open,
    // is replaced, and a room it was in lets it back in even when locked.
    const guestEntry =
      !asHost && isToken(given)
        ? existing.find((s) => !s.member.host && s.member.token === given)
        : undefined;
    const known =
      !asHost && isToken(given) && (guestEntry !== undefined || this.inGrace(meta, given));
    // A guest coming back keeps its member token; anyone else gets a new one.
    const memberToken = asHost ? undefined : known ? given : token();
    if (!asHost) {
      if (isToken(given) && meta.removed.includes(given)) return json(403, { error: "removed" });
      if (meta.settings.locked && !known) return json(403, { error: "locked" });
      if (existing.length - (guestEntry ? 1 : 0) >= MAX_MEMBERS) {
        return json(403, { error: "full" });
      }
      this.forget(meta, memberToken!);
      meta.tokens = [...(meta.tokens ?? []), memberToken!];
    }
    const id = guestEntry?.member.id ?? `m${meta.nextId++}`;
    let name = cleanName(url.searchParams.get("name"));
    if (!name) name = guestEntry?.member.name ?? (asHost ? "Host" : `Guest ${meta.nextGuest++}`);
    const oldEntry = tokenOk ? existing.find((s) => s.member.host) : guestEntry;
    const others = oldEntry ? existing.filter((s) => s !== oldEntry) : existing;
    const taken = others.map((s) => s.member.name);
    if (!asHost && meta.hostName) taken.push(meta.hostName);
    name = freeName(name, taken);
    if (asHost) meta.hostName = name;
    await this.saveMeta(meta);
    // A host here: no wait for one; the idle check is the only alarm.
    if (asHost) await this.ctx.storage.setAlarm(meta.stateAt + IDLE_MS);
    if (oldEntry) {
      oldEntry.ws.serializeAttachment({ ...oldEntry.member, host: false, gone: true });
      try {
        oldEntry.ws.close(1000, "replaced");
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
      strikes: 0,
    };
    server.serializeAttachment(member);
    const all = [...others, { ws: server, member }];
    const members = this.memberList(all);
    const hasHost = asHost || others.some((s) => s.member.host);
    this.send(server, {
      type: "welcome",
      protocol: PROTOCOL,
      code: meta.code,
      you: id,
      host_token: asHost ? meta.hostToken : undefined,
      member_token: memberToken,
      members,
      settings: meta.settings,
      state: meta.state ? { ...meta.state, age_ms: Date.now() - meta.stateAt } : null,
      host_grace_ms: await this.hostGrace(hasHost),
    });
    this.broadcastTo(others, { type: "members", members });
    return new Response(null, { status: 101, webSocket: client_ });
  }

  async webSocketMessage(ws: WebSocket, raw: string | ArrayBuffer) {
    const me = ws.deserializeAttachment() as Member;
    // Someone removed, left or taken over, and a room that ended: nothing more is heard.
    if (me.gone || this.ended) return;
    const now = Date.now();
    let w = this.windows.get(ws);
    if (!w || now - w.win >= WINDOW_MS) {
      w = { win: now, count: 0 };
      this.windows.set(ws, w);
    }
    w.count++;
    if (w.count > FLOOD) {
      return ws.close(1008, "rate_limited");
    }
    if (w.count > PER_SOCKET) {
      // A socket over its own limit is told once per window, and closed after `STRIKES`
      // such windows within `STRIKE_SPAN_MS`.
      if (w.count === PER_SOCKET + 1) {
        if (!me.strikesAt || now - me.strikesAt >= STRIKE_SPAN_MS) {
          me.strikes = 0;
          me.strikesAt = now;
        }
        me.strikes++;
        ws.serializeAttachment(me);
        this.send(ws, { type: "error", code: "rate_limited" });
      }
      if (me.strikes >= STRIKES) ws.close(1008, "rate_limited");
      return;
    }
    if (!me.host) {
      // The guests together: past the room's limit their messages are dropped, held against
      // no one (whoever sends next isn't to blame). The host is held only by its own limit.
      if (now - this.roomWin >= WINDOW_MS) {
        this.roomWin = now;
        this.roomCount = 0;
      }
      if (++this.roomCount > PER_ROOM) return;
    }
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
        await this.saveMeta(meta);
        this.broadcast({ type: "state", ...state, age_ms: 0 }, ws);
        return;
      }
      case "settings": {
        if (!me.host) return;
        const wasLocked = meta.settings.locked;
        meta.settings = {
          control: msg.control === "everyone" ? "everyone" : "host",
          skip_unplayable: msg.skip_unplayable === true,
          locked: msg.locked === true,
        };
        // Locking keeps a way back for the people here only: a connection that dropped before
        // it may be the spare one of someone the host just removed.
        if (meta.settings.locked && !wasLocked) this.forgetAway(meta);
        await this.saveMeta(meta);
        this.broadcast({ type: "settings", ...meta.settings });
        return;
      }
      case "remove": {
        if (!me.host) return;
        const found = this.liveSockets(ws).find((s) => s.member.id === msg.id);
        if (!found) {
          // Someone who dropped just before the host pressed: they don't come back either.
          if (meta.settings.locked) {
            this.forgetAway(meta);
            await this.saveMeta(meta);
          }
          return;
        }
        const { ws: target, member: them } = found;
        if (them.token && !meta.removed.includes(them.token)) {
          meta.removed = [...meta.removed, them.token].slice(-MAX_REMOVED);
          this.forget(meta, them.token);
        }
        // As when locking: a connection that has dropped may be a spare one of theirs.
        if (meta.settings.locked) this.forgetAway(meta);
        await this.saveMeta(meta);
        this.send(target, { type: "ended", reason: "removed" });
        return this.leave(target, them, "removed");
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
        await this.saveMeta(meta);
        const live = this.liveSockets();
        const host = live.find((s) => s.member.host)?.ws;
        if (!host) return;
        let guests = 0;
        let reports = 0;
        for (const { member } of live) {
          if (member.host) continue;
          guests++;
          if (meta.reports.from.includes(member.id)) reports++;
        }
        this.send(host, {
          type: "cant_play",
          from: me.id,
          track: current,
          reports,
          guests,
        });
        return;
      }
      case "leave": {
        if (me.host) return this.end("host_left");
        if (me.token) {
          this.forget(meta, me.token);
          await this.saveMeta(meta);
        }
        return this.leave(ws, me, "left");
      }
      default:
        // Unknown types are dropped.
        return;
    }
  }

  async webSocketClose(ws: WebSocket) {
    await this.drop(ws);
  }

  async webSocketError(ws: WebSocket) {
    await this.drop(ws);
  }

  /** `ws` closed or broke off. One that left, was removed or was replaced is `gone` already. */
  private async drop(ws: WebSocket) {
    if (this.ended) return;
    const me = ws.deserializeAttachment() as Member;
    const meta = me.token && !me.gone ? await this.meta() : undefined;
    if (meta) {
      this.dropped(meta, me.token!);
      await this.saveMeta(meta);
    }
    await this.gone(ws, me);
  }

  /** While no host is here: how long until the alarm ends the room (`host_gone`), in ms. */
  private async hostGrace(hasHost: boolean): Promise<number | undefined> {
    if (hasHost) return undefined;
    const at = await this.ctx.storage.getAlarm();
    return at === null ? undefined : Math.max(0, at - Date.now());
  }

  /**
   * `ws` (`me`) is out of the room now, removed or leaving: marked gone before its socket
   * closes, so it stops counting at once and its close isn't told to the room a second time.
   */
  private leave(ws: WebSocket, me: Member, reason: string) {
    ws.serializeAttachment({ ...me, gone: true });
    try {
      ws.close(1000, reason);
    } catch {
      // Closed already.
    }
    return this.gone(ws, me);
  }

  /** `ws` (`me`) left or dropped: tell the others, and wait for a host or the empty room. */
  private async gone(ws: WebSocket, me: Member) {
    if (me.gone) return;
    const rest = this.liveSockets(ws);
    if (rest.length === 0) {
      await this.ctx.storage.setAlarm(Date.now() + EMPTY_GRACE_MS);
      return;
    }
    this.broadcastTo(rest, { type: "members", members: this.memberList(rest) });
    if (me.host && !rest.some((s) => s.member.host)) {
      this.broadcastTo(rest, { type: "host_away", grace_ms: HOST_GRACE_MS });
      await this.ctx.storage.setAlarm(Date.now() + HOST_GRACE_MS);
    }
  }

  /** The room is over: everyone is told, the sockets close, and the room is forgotten. */
  private async end(reason: string) {
    this.ended = true;
    this.cachedMeta = null;
    const live = this.liveSockets();
    this.broadcastTo(live, { type: "ended", reason });
    for (const { ws } of live) {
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
    const live = this.liveSockets();
    if (live.length === 0) {
      this.cachedMeta = null;
      await this.ctx.storage.deleteAll();
    } else if (!live.some((s) => s.member.host)) {
      await this.end("host_gone");
    } else if (Date.now() - activeAt(meta.state, meta.stateAt) >= IDLE_MS) {
      await this.end("idle");
    } else {
      await this.ctx.storage.setAlarm(activeAt(meta.state, meta.stateAt) + IDLE_MS);
    }
  }
}

