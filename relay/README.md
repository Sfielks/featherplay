# featherplay relay (Listen together)

A Cloudflare Worker with one SQLite-backed Durable Object per room. It passes a room's state
between the featherplay apps in it: the song's video id, title and artists, its position,
playing or paused, the host's next few songs, the host's room settings and the names typed in
the apps. No audio, nothing about anyone's account, no logs. A room's storage is deleted when
the room ends. The protocol is described in `src/index.ts` and, for the app,
`crates/integrations/src/together.rs`.

```sh
npm install
npm test          # Vitest in the Workers runtime (@cloudflare/vitest-plugin)
npm run check     # wrangler types, then tsc
npm run dev       # a local relay on http://127.0.0.1:8787 for two featherplays to share
```

Limits (constants in `src/rules.ts`): 10 people a room; messages of 1 KiB (a
`state` 2 KiB); 4 messages a second per connection, and 20 a second for a room's guests
together (past that a guest's message is dropped and held against no one; the host has only
its own limit); a connection is closed when it overran its own limit in 5 seconds within a
minute, or at once past 16 in one second; per IP address (an IPv6 address's
/64): 20 rooms made, joined or looked at a minute, and after 10 wrong codes in a minute the
address is turned away for 10 minutes; the host gets 2 minutes to come back (`host_away` says how long, as `grace_ms`, and a
welcome while the host is away as `host_grace_ms`), an empty room lasts 2 minutes, and a
room whose host sent nothing for 3 hours ends (counted from the end of the song it's playing,
so a long mix or sleep video doesn't end it). The host's token brings it back even while
its old connection still looks open: the new connection takes over. A guest's member token
does the same for the guest, which keeps its place (counted once) and gets back in when the
room is locked. The room knows the tokens of the guests in it, and for 2 minutes those of
guests whose connection dropped (from when it wakes, if an update or a restart dropped them).
It forgets a guest's token when they leave or are removed. A token it doesn't know is replaced
by a new one. Locking the room, or removing someone from a locked one, forgets the tokens of
guests who had dropped by then (the one removed too, if they just had), so only the people here
at that moment keep a way back: a friend who had just dropped comes in again when the host
unlocks the room for a moment.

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
never logged or sent anywhere but the relay's own isolates. Rooms never see an address.

Removing someone goes by their member token, a random token each guest gets in its welcome
and sends again (`&token=`) when it reconnects: that featherplay can't come back to the room,
while friends behind the same router can. A fresh join from the removed person still gets in
unless the room is locked, which is what the host's app suggests after a removal.

A guest who can't play the current song reports it (`cant_play`). The relay counts one
report per guest per song, drops reports for any other song, and tells the host how many of
the room's guests reported (`reports`, `guests`); the host's app skips only when more than half
did, so one guest can't skip songs for everyone and sits the song out instead.

It runs at `wss://together.featherplay.candygoogy.dev` (`npx wrangler deploy`, a custom domain on the
site's zone), the address the app connects to. Deploying needs the owner's yes.
