// One HTTP byte range (RFC 9110 14.1.2), as a browser's audio element asks for one to seek:
// "bytes=500-999", "bytes=500-" (to the end) or "bytes=-500" (the last 500 bytes).

export type ByteRange = { start: number; end: number };

/**
 * The bytes a Range header asks for in a file of `size` bytes: the range (end inclusive, cut at
 * the file's end), "unsatisfiable" when it starts past the end, or null when the header isn't one
 * range of bytes we serve (missing, malformed, several ranges): then the whole file goes, as a
 * server may.
 */
export function byteRange(header: string | null, size: number): ByteRange | "unsatisfiable" | null {
  if (!header) return null;
  const m = /^bytes=(\d*)-(\d*)$/.exec(header.trim());
  if (!m || (m[1] === "" && m[2] === "")) return null;
  if (m[1] === "") {
    // A suffix: the last n bytes.
    const n = Number(m[2]);
    if (n === 0) return "unsatisfiable";
    return { start: Math.max(0, size - n), end: size - 1 };
  }
  const start = Number(m[1]);
  const end = m[2] === "" ? size - 1 : Math.min(Number(m[2]), size - 1);
  if (start >= size) return "unsatisfiable";
  if (end < start) return null;
  return { start, end };
}
