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

Limits (constants at the top of `src/index.ts`): 10 people a room; messages of 1 KiB (a
`state` 2 KiB); 4 messages a second per connection and 20 per room, the connection closed
after 5 overrun seconds, or at once past 16 in one second; per IP address (an IPv6 address's
/64; hashed, never stored after a room ends): 20 rooms
made, joined or looked at a minute, and after 10 wrong codes in a minute the address is turned
away for 10 minutes; the host gets 2 minutes to come back, an empty room lasts 2 minutes, and a
room whose host sent nothing for 3 hours ends. The host's token brings it back even while
its old connection still looks open: the new connection takes over.

Deploying needs the owner's yes.
