import { describe, expect, it } from "vitest";
import { byteRange } from "../../worker/ranges";

describe("byteRange", () => {
  it("reads a range, an open end and a suffix", () => {
    expect(byteRange("bytes=100-199", 1000)).toEqual({ start: 100, end: 199 });
    expect(byteRange("bytes=900-", 1000)).toEqual({ start: 900, end: 999 });
    expect(byteRange("bytes=-100", 1000)).toEqual({ start: 900, end: 999 });
    expect(byteRange("bytes=0-", 1000)).toEqual({ start: 0, end: 999 });
  });
  it("cuts a range at the file's end, and a suffix longer than the file to the whole file", () => {
    expect(byteRange("bytes=500-5000", 1000)).toEqual({ start: 500, end: 999 });
    expect(byteRange("bytes=-5000", 1000)).toEqual({ start: 0, end: 999 });
  });
  it("can't satisfy a range that starts past the end, or an empty suffix", () => {
    expect(byteRange("bytes=1000-", 1000)).toBe("unsatisfiable");
    expect(byteRange("bytes=-0", 1000)).toBe("unsatisfiable");
  });
  it("leaves anything else to the whole file: none, malformed, several ranges, backwards", () => {
    for (const h of [null, "", "bytes=-", "items=0-1", "bytes=0-1,5-9", "bytes=9-1", "bytes=a-b"]) expect(byteRange(h, 1000)).toBeNull();
  });
});
