import { evictDurableObject, runDurableObjectAlarm } from "cloudflare:test";
import { env, exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

import {
  MAX_MEMBERS,
  NAME_MAX,
  clampPosition,
  cleanName,
  isVideoId,
  newCode,
  normalizeCode,
  playState,
} from "../src/index";

/** A socket with the messages it got, and a wait for the next one of a type. */
class Client {
  got: any[] = [];
  private waiters: Array<() => void> = [];
  closed = false;

  constructor(readonly ws: WebSocket) {
    ws.accept();
    ws.addEventListener("message", (e) => {
      this.got.push(JSON.parse(e.data as string));
      this.wake();
    });
    ws.addEventListener("close", () => {
      this.closed = true;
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
    expect((s.up_next as any[])[0].thumbnail).toBeUndefined();
    expect(playState({ track: { id: "nope", title: "x" } })).toBeNull();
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

  it("welcomes the host and the guests, with default names", async () => {
    const host = await connect("new");
    const w = await host.next("welcome");
    expect(w.protocol).toBe(1);
    expect(w.host_token).toBeTypeOf("string");
    expect(w.members).toEqual([{ id: w.you, name: "Host", host: true }]);
    const guest = await connect(w.code.toLowerCase().replace("-", ""), "&name=%E2%80%AE%20Bo");
    const g = await guest.next("welcome");
    expect(g.host_token).toBeUndefined();
    expect(g.members.map((m: any) => m.name)).toEqual(["Host", "Bo"]);
    const third = await connect(w.code);
    expect((await third.next("welcome")).members.map((m: any) => m.name)).toEqual([
      "Host",
      "Bo",
      "Guest 2",
    ]);
    expect((await host.next("members")).members).toHaveLength(2);
  });

  it("takes MAX_MEMBERS people", async () => {
    const { code } = await room();
    for (let i = 1; i < MAX_MEMBERS; i++) await connect(code);
    const full = await open(code);
    expect(full.status).toBe(403);
    expect(await full.json()).toEqual({ error: "full" });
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

  it("turns away an address after too many wrong codes", async () => {
    const headers = { "CF-Connecting-IP": "198.51.100.9" };
    const statuses: number[] = [];
    for (let i = 0; i < 13; i++) {
      const res = await exports.default.fetch(
        "https://relay.test/v1/rooms/ABCD-2345/peek?protocol=1",
        { headers },
      );
      statuses.push(res.status);
    }
    expect(statuses.slice(0, 10).every((s) => s === 404)).toBe(true);
    expect(statuses.at(-1)).toBe(429);
  });
});

describe("in a room", () => {
  it("passes the host's state on, and gives it to who joins later with its age", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    host.send({ type: "state", track: song, position_ms: 5000, playing: true, extra: "x" });
    const s = await guest.next("state");
    expect(s).toEqual({
      type: "state",
      track: song,
      position_ms: 5000,
      playing: true,
      up_next: [],
      age_ms: 0,
    });
    const late = await connect(code);
    const w = await late.next("welcome");
    expect(w.state.track).toEqual(song);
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

  it("lets the host remove someone, who can't come back, and lock the room", async () => {
    const { host, code } = await room();
    const ip = { "CF-Connecting-IP": "203.0.113.7" };
    const troll = await connect(code, "&name=Troll", ip);
    const w = await troll.next("welcome");
    await host.next("members");
    host.send({ type: "remove", id: w.you });
    expect((await troll.next("ended")).reason).toBe("removed");
    const again = await open(code, "", ip);
    expect(again.status).toBe(403);
    expect(await again.json()).toEqual({ error: "removed" });
    host.send({ type: "settings", locked: true });
    await host.next("settings");
    const locked = await open(code);
    expect(locked.status).toBe(403);
    expect(await locked.json()).toEqual({ error: "locked" });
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

  it("ends when the host doesn't come back", async () => {
    const { host, code } = await room();
    const guest = await connect(code);
    await guest.next("welcome");
    host.ws.close(1001, "gone");
    await guest.next("host_away");
    expect(await runDurableObjectAlarm(stub(code))).toBe(true);
    expect((await guest.next("ended")).reason).toBe("host_gone");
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
