# featherplay relay (Listen together)

A Cloudflare Worker with one SQLite-backed Durable Object per room. It passes a room's state
between the featherplay apps in it. A song has a video ID, title and artists, and can
include an album, duration and cover link. The relay shares playback position, whether
the song is playing, up to five upcoming songs, room settings and members' chosen names.
It carries no audio or account details. The relay code writes no logs and deletes a room's
storage when it ends. The protocol is described in `src/index.ts` and, for the app,
[`crates/integrations/src/together.rs`](../crates/integrations/src/together.rs).

```sh
npm install
npm test          # Vitest in the Workers runtime (@cloudflare/vitest-plugin)
npm run check     # wrangler types, then tsc
npm run dev       # a local relay on http://127.0.0.1:8787 for two featherplays to share
```

## Limits and reconnection

- A room holds up to 10 people. The relay accepts text messages up to 1,024 UTF-16
  code units, or 2,048 for `state`. Anything over 2,048 is refused before the JSON is
  parsed (`src/index.ts`).
- Each connection can send 4 messages a second. Guests together can send 20 a second.
  Excess messages are dropped. A connection closes if it exceeds its own limit in five
  one-second windows within a minute, or sends more than 16 messages in one window
  (`src/rules.ts`).
- At each Cloudflare location, one address (an IPv6 /64) can create, join or look up
  20 rooms per minute. Exceeding 10 wrong codes in a minute blocks the address for
  10 minutes (`wrangler.jsonc`, `src/rules.ts`).
- The host has 2 minutes to reconnect. The relay reports the time in `grace_ms` in
  `host_away` and `host_grace_ms` in a welcome. An empty room lasts 2 minutes. A room
  whose host sends nothing for 3 hours ends. The clock starts at the end of the current
  song so a long mix can finish.

Reconnecting with the same host or member token replaces the old connection. A guest
whose connection drops has 2 minutes to return to a locked room. Leaving or being
removed invalidates that token. Locking a room or removing someone from a locked room
also invalidates any tokens of guests who had already dropped. Those guests can come
back when the host unlocks the room.

## Who can join

A request with an `Origin` header is refused (403) before anything is counted. Browsers put it
on every WebSocket a page opens; featherplay never sends one, and no page of its site talks to
the relay. So a web page can't try codes or use up the limits from its visitors' addresses.

A name that looks like one already in the room gets a number ("Ana 2"), whatever its case,
spaces or look-alike letters (a short table in `src/rules.ts`). The host's name stays the
host's while it's away.

Addresses are only ever used as a SHA-256 hash with the day's salt: 32 random bytes, one for
the whole relay, kept by the `Salt` Durable Object and replaced by a new one on the first
request after 00:00 UTC, so the limits hold within a day and the stored keys aren't the
address itself (an unsalted hash of an IPv4 address can be reversed in minutes). The salt is
never logged or sent anywhere but the relay's own isolates. The people
in a room never see an address.

Removing someone goes by their member token, a random token each guest gets in its welcome
and sends again (`&token=`) when it reconnects: that featherplay can't come back to the room,
while friends behind the same router can. A fresh join from the removed person still gets in
unless the room is locked, which is what the host's app suggests after a removal.

A guest who can't play the current song reports it (`cant_play`). The relay counts one
report per guest per song, drops reports for any other song, and tells the host how many
guests reported (`reports`, `guests`). The host's app skips only if **Skip songs most
guests can't hear** is on and more than half the guests reported. In a room with just one guest,
that guest's report is enough. Otherwise, guests who can't play the song wait for the next one.

It runs at `wss://together.featherplay.candygoogy.dev` (`npx wrangler deploy`, a custom domain on the
site's zone), the address the app connects to. Deploying needs the owner's yes.
