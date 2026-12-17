import { describe, expect, it } from "vitest";
import { CODE_DIGITS, CODE_LETTERS, appLink, hashRoomCode, parseRoomCode } from "../../src/data/room";

// The app's own cases (crates/integrations/src/together.rs), so the page and the app read
// the same links the same way.
describe("room codes", () => {
  it("reads a code typed any way, and the app's join links", () => {
    for (const input of [
      "ABCD-2345",
      "abcd2345",
      " abcd 2345 ",
      "ABCD\u20132345",
      "https://featherplay.candygoogy.dev/join/ABCD-2345",
      "featherplay.candygoogy.dev/join/abcd-2345/?from=chat",
      "featherplay://join/ABCD-2345",
      "/join/ABCD-2345",
    ]) {
      expect(parseRoomCode(input), input).toBe("ABCD-2345");
    }
  });

  it("refuses codes with letters or digits that read alike, the wrong length, or no code", () => {
    for (const input of ["", "/join/", "/join", "ABCI-2345", "ABCL-2345", "ABCO-2345", "ABCD-2340", "ABCD-2341", "ABC-2345", "ABCDE-2345", "2345-ABCD", "ÄBCD-2345"]) {
      expect(parseRoomCode(input), input).toBeNull();
    }
  });

  it("gives back every well-formed code, whatever its letters and digits", () => {
    for (let n = 0; n < 500; n++) {
      const pick = (set: string) => set[Math.floor(Math.random() * set.length)];
      const code = `${[0, 1, 2, 3].map(() => pick(CODE_LETTERS)).join("")}-${[0, 1, 2, 3].map(() => pick(CODE_DIGITS)).join("")}`;
      expect(parseRoomCode(code)).toBe(code);
      expect(parseRoomCode(code.toLowerCase().replace("-", " "))).toBe(code);
      expect(parseRoomCode(`https://featherplay.candygoogy.dev/join/${code}#x`)).toBe(code);
    }
  });

  it("reads a code from the address's fragment, and nothing from a broken one", () => {
    expect(hashRoomCode("#ABCD-2345")).toBe("ABCD-2345");
    expect(hashRoomCode("#abcd%202345")).toBe("ABCD-2345");
    expect(hashRoomCode("")).toBeNull();
    for (const bad of ["#%", "#%E0%A4%A", "#ABCD-2345%"]) expect(hashRoomCode(bad), bad).toBeNull();
  });

  it("opens the app with its own scheme", () => {
    expect(appLink("ABCD-2345")).toBe("featherplay://join/ABCD-2345");
  });
});
