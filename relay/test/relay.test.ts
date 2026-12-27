import { evictDurableObject, runDurableObjectAlarm, runInDurableObject } from "cloudflare:test";
import { env, exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

import {
  DAY_MS,
  FLOOD,
  GUEST_GRACE_MS,
  HOST_GRACE_MS,
  IDLE_MS,
  MAX_LENGTH_MS,
  MAX_MEMBERS,
  MAX_TOKENS,
  NAME_MAX,
  PER_ROOM,
  PER_SOCKET,
  STRIKE_SPAN_MS,
  STRIKES,
  addressKey,
  clampPosition,
  cleanName,
  freeName,
  isCover,
  isVideoId,
  newCode,
  normalizeCode,
  activeAt,
  playState,
} from "../src/rules";

/** A socket with the messages it got, and a wait for the next one of a type. */
class Client {
  got: any[] = [];
  private waiters: Array<() => void> = [];
  closed = false;
  closeCode = 0;

  constructor(readonly ws: WebSocket) {
    ws.accept();
    ws.addEventListener("message", (e) => {
      this.got.push(JSON.parse(e.data as string));
      this.wake();
    });
    ws.addEventListener("close", (e) => {
      this.closed = true;
      this.closeCode = e.code;
      this.wake();
    });
  }

  private wake() {
    for (const w of this.waiters.splice(0)) w();
  }

  send(msg: unknown) {
    this.ws.send(JSON.stringify(msg));
  }

  /** The next message of `type` not taken yet. */
  async next(type: string): Promise<any> {
    for (let i = 0; i < 50; i++) {
      const at = this.got.findIndex((m) => m.type === type);
      if (at >= 0) return this.got.splice(at, 1)[0];
      await new Promise<void>((r) => {
        this.waiters.push(r);
        setTimeout(r, 100);
      });
    }
    throw new Error(`no ${type} message; got ${JSON.stringify(this.got)}`);
  }

  has(type: string): boolean {
    return this.got.some((m) => m.type === type);
  }
}

async function open(room: string, query = "", headers: Record<string, string> = {}) {
  return exports.default.fetch(`https://relay.test/v1/rooms/${room}?protocol=1${query}`, {
    headers: { Upgrade: "websocket", ...headers },
  });
}

async function connect(room: string, query = "", headers: Record<string, string> = {}) {
  const res = await open(room, query, headers);
  expect(res.status).toBe(101);
  return new Client(res.webSocket!);
}

/** A room with its host, welcomed. */
async function room(name = "Ana") {
  const host = await connect("new", `&name=${name}`);
  const welcome = await host.next("welcome");
  return { host, welcome, code: welcome.code as string };
}

function stub(code: string) {
  return env.ROOMS.getByName(code);
}

const settle = () => new Promise((r) => setTimeout(r, 150));
/** Past the relay's one-second message window. */
const nextWindow = () => new Promise((r) => setTimeout(r, 1100));

/** Out of the last seconds of a minute: the address limits count in wall-clock minutes, and a
 *  test's tries mustn't straddle two. */
async function clearOfMinuteEdge() {
  const left = 60_000 - (Date.now() % 60_000);
  if (left < 5_000) await new Promise((r) => setTimeout(r, left + 100));
}

const song = { id: "dQw4w9WgXcQ", title: "Song", artists: ["Band"], duration_ms: 200000 };

describe("codes, names and fields", () => {
  it("makes codes without look-alikes, and reads them back", () => {
    for (let i = 0; i < 200; i++) {
      const code = newCode();
      expect(code).toMatch(/^[ABCDEFGHJKMNPQRSTUVWXYZ]{4}-[2-9]{4}$/);
      expect(normalizeCode(code.toLowerCase().replace("-", ""))).toBe(code);
    }
    expect(normalizeCode("ABCD-1234")).toBeNull();
    expect(normalizeCode("ABCDE-2345")).toBeNull();
  });

  it("cleans names", () => {
    expect(cleanName("  Ana\u0000\n ")).toBe("Ana");
    expect(cleanName("x".repeat(50))).toHaveLength(NAME_MAX);
    expect(cleanName(null)).toBe("");
    expect(cleanName("\u202Eevil\u200B\u2066 one")).toBe("evil one");
  });

  it("cleans any name to short, visible text (random names)", () => {
    const pool = ["a", "Z", " ", "\n", "\t", "\u0000", "\u202E", "\u2066", "\u200B", "\u200D",
      "\uFEFF", "\uE000", "\u00E9", "\u540D", "\u{1F600}", "\u00AD", "-"];
    for (let i = 0; i < 2000; i++) {
      let raw = "";
      const n = Math.floor(Math.random() * 40);
      for (let j = 0; j < n; j++) raw += pool[Math.floor(Math.random() * pool.length)];
      const name = cleanName(raw);
      expect([...name].length).toBeLessThanOrEqual(NAME_MAX);
      expect(name).not.toMatch(/\p{C}/u);
      expect(name).toBe(name.trim());
      expect(cleanName(name)).toBe(name);
    }
  });

  it("numbers a name that looks like one already here", () => {
    const like = ["ana", " A N A", "\u0410n\u0430", "\u0391\u03BDa", "A\uFF4Ea", "Ana\u3164", "An\u2800a"];
    for (const name of like) expect(freeName(name, ["Bo", "Ana"])).toMatch(/ 2$/);
    expect(freeName("Ana", ["ana", "Ana 2", "\u0410na 3"])).toBe("Ana 4");
    expect(freeName("Lil", ["I1i"])).toBe("Lil 2");
    expect(freeName("Ana", ["Anna", "An", "An\u00E1"])).toBe("Ana");
    for (const long of ["x".repeat(NAME_MAX), "\u{1F3B5}".repeat(NAME_MAX)]) {
      const name = freeName(long, [long]);
      expect([...name]).toHaveLength(NAME_MAX);
      expect(cleanName(name)).toBe(name);
    }
  });

  it("checks video ids, positions and tracks", () => {
    expect(isVideoId("dQw4w9WgXcQ")).toBe(true);
    for (const bad of ["dQw4w9WgXc", "dQw4w9WgXcQQ", "dQw4w9WgXc!", 12345678901, null]) {
      expect(isVideoId(bad)).toBe(false);
    }
    expect(clampPosition(-5, 1000)).toBe(0);
    expect(clampPosition(5000, 1000)).toBe(1000);
    expect(clampPosition(Number.NaN, 1000)).toBeNull();
    const s = playState({
      track: { ...song, thumbnail: "javascript:alert(1)", title: "t".repeat(500), x: 1 },
      position_ms: 9e12,
      playing: "yes",
      up_next: Array(9).fill({ ...song, thumbnail: "https://i.ytimg.com/x.jpg" }),
    })!;
    const t = s.track as any;
    expect(t.thumbnail).toBeUndefined();
    expect(t.title).toHaveLength(200);
    expect(t.x).toBeUndefined();
    expect(s.position_ms).toBe(song.duration_ms);
    expect(s.playing).toBe(false);
    expect((s.up_next as any[]).length).toBe(5);
    expect((s.up_next as any[]).map((t) => t.thumbnail)).toEqual(Array(5).fill("https://i.ytimg.com/x.jpg"));
    expect(playState({ track: { id: "nope", title: "x" } })).toBeNull();
  });

  it("takes covers only from YouTube's image hosts, not look-alike domains", () => {
    for (const ok of ["https://i.ytimg.com/vi/x.jpg", "https://ytimg.com/x", "https://lh3.googleusercontent.com/a=w120"]) {
      expect(isCover(ok)).toBe(true);
    }
    for (const bad of [
      "https://evilytimg.com/x.jpg",
      "https://attacker-googleusercontent.com/x",
      "https://ytimg.com.evil.example/x",
      "http://i.ytimg.com/x.jpg",
      "https://i.ytimg.com@evil.example/x",
    ]) {
      expect(isCover(bad)).toBe(false);
    }
    for (const thumbnail of [
      "https://evilytimg.com/x.jpg",
      "https://i.ytimg.com/" + "x".repeat(400),
      "https://i.ytimg.com/x\ny",
    ]) {
      const t = { ...song, thumbnail };
      const s = playState({ track: t, up_next: [t, song] })!;
      expect((s.track as any).thumbnail).toBeUndefined();
      expect((s.up_next as any[]).map((u) => u.thumbnail)).toEqual([undefined, undefined]);
    }
  });

  it("keeps a position within a day when the song's length isn't known", () => {
    expect(clampPosition(1e300)).toBe(MAX_LENGTH_MS);
    expect(clampPosition(Number.MAX_SAFE_INTEGER, null)).toBe(MAX_LENGTH_MS);
    const { id, title } = song;
    expect(playState({ track: { id, title }, position_ms: 1e300 })!.position_ms).toBe(MAX_LENGTH_MS);
  });

  it("counts an IPv6 address's /64 as one address", () => {
    expect(addressKey("203.0.113.7")).toBe("203.0.113.7");
    expect(addressKey("2001:db8:1:2::1")).toBe("2001:db8:1:2::/64");
    expect(addressKey("2001:DB8:1:2:aaaa:bbbb:cccc:dddd")).toBe("2001:db8:1:2::/64");
    expect(addressKey("2001:db8::1")).toBe("2001:db8:0:0::/64");
    expect(addressKey("::ffff:192.0.2.1")).toBe("192.0.2.1");
  });
});

describe("opening", () => {
  it("refuses other protocols, plain requests and unknown rooms", async () => {
    const old = await exports.default.fetch("https://relay.test/v1/rooms/new?protocol=0", {
      headers: { Upgrade: "websocket" },
    });
    expect(old.status).toBe(426);
    expect(await old.json()).toEqual({ error: "protocol" });
    const plain = await exports.default.fetch("https://relay.test/v1/rooms/new?protocol=1");
    expect(plain.status).toBe(426);
    const none = await open("ABCD-2345");
    expect(none.status).toBe(404);
    expect(await none.json()).toEqual({ error: "no_room" });
    expect((await open("not-a-code")).status).toBe(404);
  });

  it("turns web pages away before anything is counted", { timeout: 15_000 }, async () => {
    const { host, code } = await room();
    await clearOfMinuteEdge();
    const visitor = { "CF-Connecting-IP": "203.0.113.90" };
    const page = { ...visitor, Origin: "https://example.com", "Sec-Fetch-Mode": "websocket" };
    for (const r of [code, "new", ...Array(15).fill("ZZZZ-9999"), `${code}/peek`]) {
      const res = await open(r, "", page);
      expect(res.status).toBe(403);
      expect(await res.json()).toEqual({ error: "origin" });
    }
    expect((await open("ABCD-2345", "", { ...visitor, Origin: "null" })).status).toBe(403);
    // The visitor's own featherplay, at the same address, still joins.
    const guest = await connect(code, "&name=Bo", visitor);
    expect((await guest.next("welcome")).members).toHaveLength(2);
    expect((await host.next("members")).members).toHaveLength(2);
  });

  it("gives each person a name of their own, and keeps the host's while it's away", async () => {
    const { host, welcome, code } = await room();
    const join = async (query: string) => {
      const c = await connect(code, query);
      const w = await c.next("welcome");
      return { c, w, name: w.members.find((m: any) => m.id === w.you).name };
    };
    const second = await join("&name=ana");
    expect(second.name).toBe("ana 2");
    // Coming back, its own old connection doesn't count, whichever way it writes its name.
    const again = await join(`&name=ana&token=${second.w.member_token}`);
    expect(again.name).toBe("ana 2");
    host.ws.close();
    await again.c.next("host_away");
    expect((await join("&name=Ana")).name).toBe("Ana 3");
    expect((await join(`&name=Ana&token=${welcome.host_token}`)).name).toBe("Ana");
  });

  it("welcomes the host and the guests, with default names", async () => {
    const host = await connect("new");
    const w = await host.next("welcome");
    expect(w.protocol).toBe(1);
    expect(w.host_token).toBeTypeOf("string");
    expect(w.members).toEqual([{ id: w.you, name: "Host", host: true }]);
    const guest = await connect(w.code.toLowerCase().replace("-", ""), "&name=%E2%80%AE%20Bo");
    const g = await guest.next("welcome");
    expect(g.host_token).toBeUndefined();
    expect(g.member_token).toMatch(/^[0-9a-f]{32}$/);
    expect(w.member_token).toBeUndefined();
    expect(g.members.map((m: any) => m.name)).toEqual(["Host", "Bo"]);
    const third = await connect(w.code);
    expect((await third.next("welcome")).members.map((m: any) => m.name)).toEqual([
      "Host",
      "Bo",
      "Guest 2",
    ]);
    expect((await host.next("members")).members).toHaveLength(2);
  });

  it("tells who hosts before joining", async () => {
    const { code } = await room("Ana");
    await connect(code);
    const res = await exports.default.fetch(`https://relay.test/v1/rooms/${code}/peek?protocol=1`);
    expect(await res.json()).toEqual({ code, host: "Ana", members: 2, locked: false });
    const none = await exports.default.fetch(
      "https://relay.test/v1/rooms/ABCD-2345/peek?protocol=1",
    );
    expect(none.status).toBe(404);
  });

  async function checkWrongCodes(code: string, address: (attempt: number) => string) {
    await clearOfMinuteEdge();
    const statuses: number[] = [];
    for (let i = 0; i < 13; i++) {
      const headers = { "CF-Connecting-IP": address(i) };
      const res = await exports.default.fetch(`https://relay.test/v1/rooms/${code}/peek?protocol=1`, {
        headers,
      });
      statuses.push(res.status);
    }
    expect(statuses.slice(0, 10)).toEqual(Array(10).fill(404));
    expect(statuses.at(-1)).toBe(429);
  }

  it("turns away an address after too many wrong codes", { timeout: 15_000 }, async () => {
    await checkWrongCodes("ABCD-2345", () => "198.51.100.9");
  });

  it("answers a code with broken percent-encoding like any wrong code, and counts it", { timeout: 15_000 }, async () => {
    const bad = await exports.default.fetch("https://relay.test/v1/rooms/%E0%A4%A?protocol=1", {
      headers: { Upgrade: "websocket" },
    });
    expect(bad.status).toBe(404);
    expect(await bad.json()).toEqual({ error: "no_room" });
    await checkWrongCodes("%", () => "198.51.100.23");
  });

  it("counts wrong codes from one IPv6 /64 together, whichever address of it tries", { timeout: 15_000 }, async () => {
    await checkWrongCodes("ABCD-2345", (i) => `2001:db8:7:7::${(i + 1).toString(16)}`);
  });
});

describe("in a room", () => {
  it("passes the host's state on, and gives it to who joins later with its age", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    const up_next = Array.from({ length: 5 }, (_, i) => ({
      ...song,
      id: String(i).padStart(11, "0"),
      thumbnail: `https://lh3.googleusercontent.com/album${i}=w120`,
    }));
    host.send({ type: "state", track: song, position_ms: 5000, playing: true, up_next, extra: "x" });
    const s = await guest.next("state");
    expect(s).toEqual({
      type: "state",
      track: song,
      position_ms: 5000,
      playing: true,
      up_next,
      age_ms: 0,
    });
    const late = await connect(code);
    const w = await late.next("welcome");
    expect(w.state.track).toEqual(song);
    expect(w.state.up_next).toEqual(up_next);
    expect(w.state.age_ms).toBeGreaterThanOrEqual(0);
  });

  it("drops a guest's state, settings and removals, and by default its controls", { timeout: 10_000 }, async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    const other = await connect(code);
    await other.next("welcome");
    await host.next("members");
    await host.next("members");
    guest.send({ type: "state", track: song, position_ms: 0, playing: true });
    guest.send({ type: "settings", control: "everyone" });
    guest.send({ type: "control", action: "next" });
    guest.send({ type: "remove", id: "m1" });
    await nextWindow();
    host.send({ type: "state", track: song, position_ms: 10000, playing: true });
    host.send({ type: "settings", control: "everyone", skip_unplayable: true });
    expect((await guest.next("settings")).control).toBe("everyone");
    expect(other.got.filter((m) => m.type === "state").map((m) => m.position_ms)).toEqual([
      10000,
    ]);
    expect(host.has("control")).toBe(false);
    expect(host.has("members")).toBe(false);
    await nextWindow();
    guest.send({ type: "control", action: "seek", position_ms: 9e9 });
    const c = await host.next("control");
    expect([c.action, c.position_ms]).toEqual(["seek", song.duration_ms]);
    guest.send({ type: "control", action: "explode" });
    guest.send({ type: "cant_play", track: "not an id" });
    await settle();
    guest.send({ type: "cant_play", track: song.id });
    expect((await host.next("cant_play")).track).toBe(song.id);
    expect(host.has("control")).toBe(false);
  });

  it("removes someone by their member token, not their address, and locks the room", async () => {
    const { host, code } = await room();
    const ip = { "CF-Connecting-IP": "203.0.113.7" };
    const troll = await connect(code, "&name=Troll", ip);
    const w = await troll.next("welcome");
    await host.next("members");
    host.send({ type: "remove", id: w.you });
    expect((await troll.next("ended")).reason).toBe("removed");
    // Their featherplay coming back with its token is turned away...
    const again = await open(code, `&token=${w.member_token}`, ip);
    expect(again.status).toBe(403);
    expect(await again.json()).toEqual({ error: "removed" });
    // ...but a friend behind the same router gets in, and keeps a token of their own.
    const friend = await connect(code, "&name=Bo", ip);
    const f = await friend.next("welcome");
    expect(f.member_token).not.toBe(w.member_token);
    friend.ws.close();
    await settle();
    const back = await connect(code, `&token=${f.member_token}`, ip);
    expect((await back.next("welcome")).member_token).toBe(f.member_token);
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    const locked = await open(code);
    expect(locked.status).toBe(403);
    expect(await locked.json()).toEqual({ error: "locked" });
  });

  it("lets a removed or leaving guest go at once, and hears nothing more from them", { timeout: 10_000 }, async () => {
    const { host, code } = await room();
    host.send({ type: "state", track: song, position_ms: 0, playing: true });
    const guests: Client[] = [];
    const ids: string[] = [];
    for (let i = 0; i < 3; i++) {
      guests.push(await connect(code));
      ids.push((await guests[i].next("welcome")).you);
      await host.next("members");
    }
    const [removed, leaving, stays] = guests;
    const removedId = ids[0];
    await nextWindow();
    host.send({ type: "remove", id: removedId });
    expect((await stays.next("members")).members).toHaveLength(3);
    leaving.send({ type: "leave" });
    leaving.send({ type: "cant_play", track: song.id });
    expect((await stays.next("members")).members).toHaveLength(2);
    const peek = await exports.default.fetch(`https://relay.test/v1/rooms/${code}/peek?protocol=1`);
    expect(((await peek.json()) as { members: number }).members).toBe(2);
    // Their sockets closing later doesn't tell the room again.
    for (let i = 0; i < 20 && !(removed.closed && leaving.closed); i++) await settle();
    await settle();
    expect(stays.has("members"), "members again").toBe(false);
    expect(host.has("cant_play"), "cant_play").toBe(false);
  });

  it("takes a guest back by its member token, in its own place, also in a locked room", { timeout: 10_000 }, async () => {
    const { host, code } = await room();
    const guest = await connect(code, "&name=Bo");
    const w = await guest.next("welcome");
    await host.next("members");
    host.send({ type: "settings", locked: true });
    await guest.next("settings");
    // Its old connection still looks open, as after a network change.
    const back = await connect(code, `&token=${w.member_token}`);
    const b = await back.next("welcome");
    expect([b.you, b.member_token]).toEqual([w.you, w.member_token]);
    expect(b.members.map((m: any) => m.name)).toEqual(["Ana", "Bo"]);
    for (let i = 0; i < 20 && !guest.closed; i++) await settle();
    expect(guest.closed).toBe(true);
    expect((await host.next("members")).members).toHaveLength(2);
    await settle();
    expect(host.has("members")).toBe(false);
    // Back again after the relay heard it drop.
    back.ws.close();
    await host.next("members");
    const again = await connect(code, `&token=${w.member_token}`);
    expect((await again.next("welcome")).member_token).toBe(w.member_token);
    // Someone new, or a token this room never gave, is still kept out.
    const made = await open(code, `&token=${"ab".repeat(16)}`);
    expect(await made.json()).toEqual({ error: "locked" });
    expect((await open(code)).status).toBe(403);
  });

  it("forgets a guest's token when they leave or are removed, so a lock keeps them out", { timeout: 10_000 }, async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    const g = await guest.next("welcome");
    const second = await connect(code);
    const spare = (await second.next("welcome")).member_token;
    second.send({ type: "leave" });
    for (let i = 0; i < 20 && !second.closed; i++) await settle();
    // A third that only drops, just before the lock.
    const third = await connect(code);
    const dropped = (await third.next("welcome")).member_token;
    host.got = [];
    third.ws.close();
    while ((await host.next("members")).members.length > 2);
    host.send({ type: "remove", id: g.you });
    await guest.next("ended");
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    const statuses: number[] = [];
    for (const t of [g.member_token, spare, dropped]) {
      statuses.push((await open(code, `&token=${t}`)).status);
    }
    expect(statuses).toEqual([403, 403, 403]);
    // Unlocked for a moment, a friend who had dropped gets in.
    await nextWindow();
    host.send({ type: "settings", locked: false });
    await host.next("settings");
    const friend = await connect(code, `&token=${dropped}`);
    expect((await friend.next("welcome")).member_token).toMatch(/^[0-9a-f]{32}$/);
  });

  it("keeps the token of everyone here, however many others pass through", { timeout: 20_000 }, async () => {
    const { host, code } = await room();
    const friend = await connect(code);
    const token = (await friend.next("welcome")).member_token;
    for (let i = 0; i <= MAX_TOKENS; i++) {
      const passing = await connect(code);
      passing.ws.close();
      while ((await host.next("members")).members.length > 2);
    }
    await nextWindow();
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    friend.ws.close();
    await host.next("members");
    const back = await connect(code, `&token=${token}`);
    expect((await back.next("welcome")).member_token).toBe(token);
  });

  it("keeps a dropped guest out once someone is removed from the locked room", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    const g = await guest.next("welcome");
    const second = await connect(code);
    const dropped = (await second.next("welcome")).member_token;
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    host.got = [];
    second.ws.close();
    while ((await host.next("members")).members.length > 2);
    host.send({ type: "remove", id: g.you });
    await guest.next("ended");
    expect(await (await open(code, `&token=${dropped}`)).json()).toEqual({ error: "locked" });
  });

  it("keeps out a guest removed from the locked room just after they dropped", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    const g = await guest.next("welcome");
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    host.got = [];
    guest.ws.close();
    while ((await host.next("members")).members.length > 1);
    host.send({ type: "remove", id: g.you });
    // Heard in order, so the removal is through once this is answered.
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    expect(await (await open(code, `&token=${g.member_token}`)).json()).toEqual({ error: "locked" });
  });

  it("lets a dropped guest back into a locked room for the grace, and not after it", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    const token = (await guest.next("welcome")).member_token;
    await host.next("members");
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    guest.ws.close();
    await host.next("members");
    // The time the drop was heard, moved back in the room's storage.
    const droppedAgo = (ms: number) =>
      runInDurableObject(stub(code), async (_, state) => {
        const meta = (await state.storage.get<any>("meta"))!;
        meta.away[token] = Date.now() - ms;
        await state.storage.put("meta", meta);
      });
    await droppedAgo(GUEST_GRACE_MS - 10_000);
    await evictDurableObject(stub(code));
    const back = await connect(code, `&token=${token}`);
    expect((await back.next("welcome")).member_token).toBe(token);
    back.ws.close();
    await host.next("members");
    await host.next("members");
    await droppedAgo(GUEST_GRACE_MS);
    await evictDurableObject(stub(code));
    expect(await (await open(code, `&token=${token}`)).json()).toEqual({ error: "locked" });
  });

  it("gives a new token for one it doesn't know", async () => {
    const { code } = await room();
    const made = "ab".repeat(16);
    const guest = await connect(code, `&token=${made}`);
    const given = (await guest.next("welcome")).member_token;
    expect(given).toMatch(/^[0-9a-f]{32}$/);
    expect(given).not.toBe(made);
  });

  it("takes guests back after an update or a restart that dropped them unheard", async () => {
    const { host, code } = await room();
    const kept = "cd".repeat(16);
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    // As the relay before `away` left it: the tokens alone, their sockets gone.
    await runInDurableObject(stub(code), async (_, state) => {
      const { away: _away, ...meta } = (await state.storage.get<any>("meta"))!;
      await state.storage.put("meta", { ...meta, tokens: [kept] });
    });
    await evictDurableObject(stub(code));
    const back = await connect(code, `&token=${kept}`);
    expect((await back.next("welcome")).member_token).toBe(kept);
  });

  /** The messages below are what featherplay 0.11.1 writes, and the answers what it reads: it
   *  must keep working for as long as people use it. */
  it("carries 0.11.1's host and guest through a room", { timeout: 20_000 }, async () => {
    const host = await connect("new", "&name=Ana");
    const h = await host.next("welcome");
    const settings = { control: "host", skip_unplayable: false, locked: false };
    const hostKeys = ["type", "protocol", "code", "you", "host_token", "members", "settings", "state"];
    expect(Object.keys(h).sort()).toEqual([...hostKeys].sort());
    expect([h.protocol, h.settings, h.state]).toEqual([1, settings, null]);
    host.send({ type: "state", track: song, position_ms: 5, playing: true });
    host.send({ type: "settings", ...settings });
    expect(await host.next("settings")).toEqual({ type: "settings", ...settings });

    const join = async (query = "") => {
      const c = await connect(h.code, `&name=Bo${query}`);
      return { c, w: await c.next("welcome") };
    };
    const { c: guest, w: g } = await join();
    const guestKeys = hostKeys.map((k) => (k === "host_token" ? "member_token" : k));
    expect(Object.keys(g).sort()).toEqual([...guestKeys].sort());
    expect(g.state).toMatchObject({ track: song, position_ms: 5, playing: true });
    await host.next("members");

    // Reconnecting, both in a locked room: the same tokens, the guest told of the host's wait.
    host.send({ type: "settings", ...settings, locked: true });
    expect((await guest.next("settings")).locked).toBe(true);
    guest.ws.close();
    expect((await host.next("members")).members).toHaveLength(1);
    const again = await join(`&token=${g.member_token}`);
    expect(again.w.member_token).toBe(g.member_token);
    host.ws.close();
    expect((await again.c.next("host_away")).grace_ms).toBe(120_000);
    const back = await connect(h.code, `&name=Ana&token=${h.host_token}`);
    expect((await back.next("welcome")).host_token).toBe(h.host_token);

    // Leaving, then joining again with the token it kept: a new one, which it keeps instead.
    back.send({ type: "settings", ...settings });
    await again.c.next("settings");
    again.c.send({ type: "leave" });
    for (let i = 0; i < 20 && !again.c.closed; i++) await settle();
    const rejoined = await join(`&token=${g.member_token}`);
    expect(rejoined.w.member_token).toMatch(/^[0-9a-f]{32}$/);
    expect(rejoined.w.member_token).not.toBe(g.member_token);

    back.send({ type: "remove", id: rejoined.w.you });
    expect(await rejoined.c.next("ended")).toEqual({ type: "ended", reason: "removed" });
    const refused = await open(h.code, `&name=Bo&token=${rejoined.w.member_token}`);
    expect([refused.status, await refused.json()]).toEqual([403, { error: "removed" }]);

    const last = await join();
    back.send({ type: "leave" });
    expect(await last.c.next("ended")).toEqual({ type: "ended", reason: "host_left" });
  });

  it("refuses new guests in a full room but lets a returning guest replace its connection", async () => {
    const { code } = await room();
    const guest = await connect(code);
    const w = await guest.next("welcome");
    for (let i = 2; i < MAX_MEMBERS; i++) await connect(code);
    const full = await open(code);
    expect(full.status).toBe(403);
    expect(await full.json()).toEqual({ error: "full" });
    const back = await connect(code, `&token=${w.member_token}`);
    expect((await back.next("welcome")).members).toHaveLength(MAX_MEMBERS);
  });

  it("counts one report per guest for the playing song, so one guest can't skip it", async () => {
    const { host, code } = await room();
    const guests: Client[] = [];
    for (let i = 0; i < 3; i++) {
      guests.push(await connect(code));
      await guests[i].next("welcome");
      await host.next("members");
    }
    host.send({ type: "state", track: song, position_ms: 0, playing: true });
    await guests[0].next("state");
    const [griefer, second] = guests;
    for (let i = 0; i < 3; i++) griefer.send({ type: "cant_play", track: song.id });
    griefer.send({ type: "cant_play", track: "aaaaaaaaaaa" });
    const first = await host.next("cant_play");
    expect([first.reports, first.guests]).toEqual([1, 3]);
    await settle();
    expect(host.has("cant_play")).toBe(false);
    // Coming back as someone new doesn't count twice: only guests here now count.
    griefer.ws.close();
    await host.next("members");
    const again = await connect(code);
    await again.next("welcome");
    await host.next("members");
    again.send({ type: "cant_play", track: song.id });
    expect((await host.next("cant_play")).reports).toBe(1);
    second.send({ type: "cant_play", track: song.id });
    const most = await host.next("cant_play");
    expect([most.reports, most.guests]).toEqual([2, 3]);
    // A new song starts the count again.
    host.send({ type: "state", track: { ...song, id: "aaaaaaaaaaa" }, position_ms: 0, playing: true });
    await second.next("state");
    await nextWindow();
    second.send({ type: "cant_play", track: "aaaaaaaaaaa" });
    expect((await host.next("cant_play")).reports).toBe(1);
  });

  it("refuses messages that aren't the protocol's, and drops unknown ones", async () => {
    const { host } = await room();
    host.ws.send("{not json");
    expect((await host.next("error")).code).toBe("bad_message");
    await nextWindow();
    host.send({ type: "state", track: { title: "no id" } });
    expect((await host.next("error")).code).toBe("bad_message");
    await nextWindow();
    host.send({ type: "settings", pad: "x".repeat(1100) });
    expect((await host.next("error")).code).toBe("bad_message");
    await nextWindow();
    host.send({ type: "from_the_future" });
    host.send({ type: "settings", control: "host" });
    await host.next("settings");
    expect(host.has("error")).toBe(false);
  });

  it("limits how fast a socket sends", async () => {
    const { host } = await room();
    for (let i = 0; i < 6; i++) host.send({ type: "settings", control: "host" });
    expect((await host.next("error")).code).toBe("rate_limited");
  });

  it("holds a busy room to its limit without blaming the host or the guest who sent last", async () => {
    const { host, code } = await room();
    const guests: Client[] = [];
    for (let i = 0; i <= PER_ROOM / PER_SOCKET; i++) {
      guests.push(await connect(code));
      await guests[i].next("welcome");
    }
    await nextWindow();
    const late = guests.pop()!;
    // The other guests fill the room's second, each within its own limit.
    for (const g of guests) for (let i = 0; i < PER_SOCKET; i++) g.ws.send('{"type":"x"}');
    await settle();
    late.ws.send('{"type":"x"}');
    host.send({ type: "settings", control: "everyone" });
    expect((await late.next("settings")).control).toBe("everyone");
    expect(host.has("error")).toBe(false);
    expect(late.has("error")).toBe(false);
  });

  it("forgets a socket's overruns after a while, so a long room doesn't add them up", async () => {
    const { host, code } = await room();
    await runInDurableObject(stub(code), (_, state) => {
      for (const ws of state.getWebSockets()) {
        const m = ws.deserializeAttachment();
        ws.serializeAttachment({ ...m, strikes: STRIKES - 1, strikesAt: Date.now() - STRIKE_SPAN_MS - 1 });
      }
    });
    for (let i = 0; i <= PER_SOCKET; i++) host.send({ type: "settings", control: "host" });
    expect((await host.next("error")).code).toBe("rate_limited");
    await settle();
    expect(host.closed).toBe(false);
  });

  it("closes a flooding socket in its first second", async () => {
    const { code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    for (let i = 0; i < FLOOD + 30; i++) guest.ws.send('{"type":"x"}');
    for (let i = 0; i < 20 && !guest.closed; i++) await settle();
    expect(guest.closed).toBe(true);
    expect(guest.closeCode).toBe(1008);
    expect(guest.got.filter((m) => m.code === "rate_limited").length).toBeLessThanOrEqual(1);
  });

  it("keeps the room through hibernation", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    await evictDurableObject(stub(code));
    host.send({ type: "state", track: song, position_ms: 1, playing: false });
    expect((await guest.next("state")).track.id).toBe(song.id);
  });
});

describe("ending", () => {
  it("ends when the host leaves", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    host.send({ type: "leave" });
    expect((await guest.next("ended")).reason).toBe("host_left");
    expect((await open(code)).status).toBe(404);
  });

  it("waits for a host who dropped, who can come back with the token", async () => {
    const { host, welcome, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    host.ws.close(1001, "gone");
    await guest.next("host_away");
    const back = await connect(code, `&token=${welcome.host_token}`);
    const w = await back.next("welcome");
    expect(w.members.find((m: any) => m.id === w.you).host).toBe(true);
    // Back in time: the alarm left is the idle check, which keeps the room.
    await runDurableObjectAlarm(stub(code));
    guest.got = [];
    back.send({ type: "state", track: song, position_ms: 1, playing: true });
    expect((await guest.next("state")).position_ms).toBe(1);
  });

  it("lets the host's new connection take over from one that still looks open", async () => {
    const { host, welcome, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    // The old socket stays open, as after a network change the relay hasn't heard of.
    const back = await connect(code, `&name=Ana&token=${welcome.host_token}`);
    const w = await back.next("welcome");
    expect(w.host_token).toBe(welcome.host_token);
    expect(w.members.filter((m: any) => m.host).map((m: any) => m.id)).toEqual([w.you]);
    expect(w.members).toHaveLength(2);
    for (let i = 0; i < 20 && !host.closed; i++) await settle();
    expect(host.closed).toBe(true);
    const members = (await guest.next("members")).members;
    expect(members.filter((m: any) => m.host).map((m: any) => m.id)).toEqual([w.you]);
    back.send({ type: "state", track: song, position_ms: 7, playing: true });
    expect((await guest.next("state")).position_ms).toBe(7);
    expect(guest.has("host_away")).toBe(false);
  });

  it("starts the host's grace when a restart lost the sockets but left the idle alarm", async () => {
    const { code } = await room();
    const guest = await connect(code);
    const { member_token } = await guest.next("welcome");
    // Copy the previous relay's stored room into a cold object without the sockets.
    const cold = code === "ABCD-2345" ? "EFGH-2345" : "ABCD-2345";
    const saved = await runInDurableObject(stub(code), async (_, state) => {
      const { hostName, away, ...meta } = (await state.storage.get<any>("meta"))!;
      return { meta, alarm: await state.storage.getAlarm() };
    });
    await runInDurableObject(stub(cold), async (_, state) => {
      await state.storage.put("meta", { ...saved.meta, code: cold });
      await state.storage.setAlarm(saved.alarm!);
    });
    await evictDurableObject(stub(cold));
    const back = await connect(cold, `&token=${member_token}`);
    const welcome = await back.next("welcome");
    expect(welcome.member_token).toBe(member_token);
    expect(welcome.host_grace_ms).toBeGreaterThan(0);
    expect(welcome.host_grace_ms).toBeLessThanOrEqual(HOST_GRACE_MS);
    const deadline = Date.now() + 30_000;
    await runInDurableObject(stub(cold), async (_, state) => {
      const alarm = await state.storage.getAlarm();
      expect(alarm).toBeGreaterThan(Date.now());
      expect(alarm).toBeLessThanOrEqual(Date.now() + HOST_GRACE_MS);
      await state.storage.setAlarm(deadline);
    });
    await evictDurableObject(stub(cold));
    const late = await connect(cold);
    expect((await late.next("welcome")).host_grace_ms).toBeLessThanOrEqual(30_000);
    expect(await runInDurableObject(stub(cold), (_, state) => state.storage.getAlarm())).toBe(deadline);
    await runDurableObjectAlarm(stub(cold));
    expect((await back.next("ended")).reason).toBe("host_gone");
  });

  it("ends when the host doesn't come back", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    host.ws.close(1001, "gone");
    expect((await guest.next("host_away")).grace_ms).toBe(120_000);
    // Someone joining meanwhile hears how long the room still waits.
    const late = await connect(code);
    const grace = (await late.next("welcome")).host_grace_ms;
    expect(grace).toBeGreaterThan(0);
    expect(grace).toBeLessThanOrEqual(120_000);
    expect(await runDurableObjectAlarm(stub(code))).toBe(true);
    expect((await guest.next("ended")).reason).toBe("host_gone");
  });

  it("isn't idle while the host's long song still plays, and is once it has ended", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    const mix = { ...song, duration_ms: 4 * 3600_000 };
    host.send({ type: "state", track: mix, position_ms: 0, playing: true });
    await guest.next("state");
    const sentAgo = async (ms: number) =>
      runInDurableObject(stub(code), async (instance) => {
        // The room's own fields, which its type keeps private.
        const room = instance as unknown as {
          meta(): Promise<{ stateAt: number }>;
          saveMeta(meta: unknown): Promise<void>;
        };
        const meta = await room.meta();
        meta.stateAt = Date.now() - ms;
        await room.saveMeta(meta);
      });
    // Nothing sent for over 3 hours, an hour of the song left: kept.
    await sentAgo(IDLE_MS + 60_000);
    await runDurableObjectAlarm(stub(code));
    await settle();
    expect(guest.has("ended")).toBe(false);
    // The song ended over 3 hours ago: idle.
    await sentAgo(mix.duration_ms + IDLE_MS + 60_000);
    await runDurableObjectAlarm(stub(code));
    expect((await guest.next("ended")).reason).toBe("idle");
  });

  it("forgets an empty room", async () => {
    const { host, code } = await room();
    host.ws.close(1000, "bye");
    for (let i = 0; i < 20; i++) {
      await settle();
      await runDurableObjectAlarm(stub(code));
      if ((await open(code)).status === 404) return;
    }
    throw new Error("the room is still there");
  });
});

describe("activeAt", () => {
  it("counts a playing song of known length to its end, and nothing else", () => {
    const t = { id: "dQw4w9WgXcQ", duration_ms: 10_000 };
    expect(activeAt({ track: t, position_ms: 4_000, playing: true }, 100)).toBe(6_100);
    expect(activeAt({ track: t, position_ms: 4_000, playing: false }, 100)).toBe(100);
    expect(activeAt({ track: { id: "dQw4w9WgXcQ" }, position_ms: 0, playing: true }, 100)).toBe(100);
    expect(activeAt({ track: t, position_ms: 20_000, playing: true }, 100)).toBe(100);
    expect(activeAt({ track: null, position_ms: 0, playing: true }, 100)).toBe(100);
    expect(activeAt(null, 100)).toBe(100);
  });
});

describe("address hashes", () => {
  it("salts them with a random salt that changes with the day", async () => {
    const salt = env.SALT.getByName("salt");
    const today = await salt.today();
    expect(today.value).toMatch(/^[0-9a-f]{64}$/);
    expect(await salt.today()).toEqual(today);
    // Yesterday's salt is replaced, not kept next to the new one.
    await runInDurableObject(salt, (_, state) =>
      state.storage.put("salt", { day: today.day - 1, value: today.value }),
    );
    const fresh = await salt.today();
    expect(fresh.day).toBe(Math.floor(Date.now() / DAY_MS));
    expect(fresh.value).not.toBe(today.value);
    await runInDurableObject(salt, async (_, state) => {
      expect([...(await state.storage.list()).keys()]).toEqual(["salt"]);
    });
  });
});
