// The site's one Worker: byte ranges for the songs' sound files (/music/*, wrangler.jsonc's
// run_worker_first). Cloudflare's static assets answer a Range request with the whole file and
// no Accept-Ranges, and without ranges a browser can seek a song only within what it has already
// downloaded: the demo, which opens a song part-way, would start it from 0:00. So the file comes
// through the assets binding and the asked-for bytes go back as 206 Partial Content. Every other
// path is served straight from the static assets, without this Worker.
import { byteRange } from "./ranges";

type Env = { ASSETS: { fetch(request: Request): Promise<Response> } };

/** The cache rule public/_headers gives /music/*, in case the binding's answer lacks it. */
const CACHE = "public, max-age=604800";

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const asset = await env.ASSETS.fetch(request);
    if ((request.method !== "GET" && request.method !== "HEAD") || asset.status !== 200) return asset;
    const headers = new Headers(asset.headers);
    headers.set("Accept-Ranges", "bytes");
    if (!headers.has("Cache-Control")) headers.set("Cache-Control", CACHE);
    // HEAD describes the whole file. Its empty body cannot be used to resolve byte ranges.
    if (request.method === "HEAD") return new Response(null, { status: 200, headers });
    const range = request.headers.get("Range");
    const ifRange = request.headers.get("If-Range");
    // No range, or one for another version of the file: the whole file.
    if (!range || (ifRange !== null && ifRange !== asset.headers.get("ETag"))) {
      return new Response(asset.body, { status: 200, headers });
    }
    const body = await asset.arrayBuffer();
    const size = body.byteLength;
    const r = byteRange(range, size);
    if (r === null) return new Response(body, { status: 200, headers });
    headers.delete("Content-Encoding");
    if (r === "unsatisfiable") {
      headers.set("Content-Range", `bytes */${size}`);
      headers.set("Content-Length", "0");
      return new Response(null, { status: 416, headers });
    }
    headers.set("Content-Range", `bytes ${r.start}-${r.end}/${size}`);
    headers.set("Content-Length", String(r.end - r.start + 1));
    return new Response(body.slice(r.start, r.end + 1), { status: 206, headers });
  },
};
