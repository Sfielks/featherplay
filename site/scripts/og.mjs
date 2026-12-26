// Draw the share artwork from the site's own assets. No running server or audio.
// node scripts/og.mjs [home.jpg] [invite.jpg]
import { readFileSync, writeFileSync } from "node:fs";
import { chromium } from "@playwright/test";

const asset = (path, type) => "data:" + type + ";base64," + readFileSync(new URL("../public/" + path, import.meta.url)).toString("base64");
/** The memory stop's still in the dark: the tray icon, from above. */
const still = JSON.parse(readFileSync(new URL("../src/scene/manifest.json", import.meta.url), "utf8")).stills.dark.icon.file;
const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  const jpeg = await page.evaluate(async ({ font, mark, scene, covers }) => {
    const face = new FontFace("Manrope", "url(" + font + ")", { weight: "400 800" });
    document.fonts.add(await face.load());
    const [logo, icon, blue, gold] = await Promise.all([mark, scene, ...covers].map(async (src) => {
      const img = new Image();
      img.src = src;
      await img.decode();
      return img;
    }));

    const canvas = document.createElement("canvas");
    canvas.width = 1200;
    canvas.height = 630;
    const c = canvas.getContext("2d");
    function draw(invite) {
      c.reset();

      function type(str, size, x, y, colour = "#faf8f3", weight = 800, tracking = -.05) {
        c.font = weight + " " + size + "px Manrope";
        c.letterSpacing = size * tracking + "px";
        c.fillStyle = colour;
        c.fillText(str, x, y);
      }
      /** The invitation's picture: a record out of its sleeve. */
      function record() {
        const sky = c.createRadialGradient(870, 180, 0, 780, 210, 810);
        sky.addColorStop(0, "#d89079");
        sky.addColorStop(.52, "#703848");
        sky.addColorStop(1, "#241527");
        c.fillStyle = sky;
        c.fillRect(0, 0, 1200, 630);

        function shadow() {
          c.shadowColor = "#03081ba6";
          c.shadowOffsetY = 22;
          c.shadowBlur = 42;
        }
        // Leave the far edge of the record outside the frame.
        c.save();
        c.translate(1048, 320);
        function circle(r) {
          c.beginPath();
          c.arc(0, 0, r, 0, 2 * Math.PI);
        }
        shadow();
        const sheen = c.createConicGradient(-.64, 0, 0);
        ["#525461", "#15151c", "#08090f", "#1a1b24", "#41444d", "#101018", "#090a0f", "#191920", "#525461"]
          .forEach((colour, i) => sheen.addColorStop(i / 8, colour));
        c.fillStyle = sheen;
        circle(226);
        c.fill();
        c.shadowColor = "transparent";
        for (let r = 76; r < 219; r += 2) {
          circle(r);
          c.strokeStyle = r % 32 === 0 ? "#fff3" : "#ffffff14";
          c.stroke();
        }
        circle(72);
        c.fillStyle = "#d4a23a";
        c.fill();
        circle(60);
        c.clip();
        c.drawImage(gold, -60, -60, 120, 120);
        circle(7);
        c.fillStyle = "#151722";
        c.fill();
        c.restore();

        function sleeve(img, x, y, angle) {
          c.save();
          c.translate(x, y);
          c.rotate(angle);
          shadow();
          c.beginPath();
          c.roundRect(-201, -201, 402, 402, 7);
          c.fillStyle = "#142239";
          c.fill();
          c.clip();
          c.shadowColor = "transparent";
          c.drawImage(img, -201, -201, 402, 402);
          if (img === gold) {
            const ink = "#faf8f3";
            type("Origami", 21, -179, -166, ink);
            type("SCOTT BUCKLEY", 10, -80, -166, ink, 800, .05);
            type("FP / 05", 11, 138, -166, ink, 800, .04);
            type("featherplay", 16, 93, 177);
            for (let i = 0; i < 50; i += 4) c.fillRect(-176 + i, 159, i % 3 + 1, 18);
          }
          c.lineWidth = 3;
          c.strokeStyle = "#ffffff54";
          c.stroke();
          c.restore();
        }
        sleeve(blue, 786, 266, .11);
        sleeve(gold, 767, 344, -.115);
      }
      if (invite) record();
      // The home page's: the icon as the opening shows it, 16:9, so a little off the top and the bottom.
      else c.drawImage(icon, 0, (630 - 675) / 2, 1200, 675);

      c.drawImage(logo, 66, 75, 58, 58);
      type("featherplay", 45, 136, 119);
      const accent = invite ? "#ffd0ac" : "#b8d5ff";
      if (invite) {
        type("Listen", 100, 64, 290);
        type("together.", 100, 64, 395, accent);
      } else {
        type("Light enough", 75, 64, 260);
        type("to forget it’s", 75, 64, 340);
        type("running.", 75, 64, 420, accent);
      }
      c.lineWidth = 4;
      c.lineCap = "round";
      c.strokeStyle = accent;
      c.stroke(new Path2D(invite ? "M69 443Q206 412 452 431Q221 428 153 443" : "M69 461Q202 437 349 451Q221 448 153 461"));
      const copy = invite ? ["Your friend saved you a seat.", "Join the room in featherplay."] : ["A free, native music player", "for Windows and Linux"];
      copy.forEach((line, i) => type(line, 30, 68, 522 + 38 * i, invite ? "#ffdcd2" : "#dce6fa", 600, -.025));
      return canvas.toDataURL("image/jpeg", .91).split(",")[1];
    }
    return [draw(false), draw(true)];
  }, {
    font: asset("fonts/manrope-latin-400-800.woff2", "font/woff2"),
    mark: asset("tri-vane.svg", "image/svg+xml"),
    scene: asset("scene/" + still, "image/webp"),
    covers: ["she-dreams-in-blue", "origami"].map((id) => asset("covers/" + id + ".avif", "image/avif")),
  });
  for (const [i, file] of ["og.jpg", "og-join.jpg"].entries()) {
    writeFileSync(process.argv[2 + i] ?? new URL("../public/" + file, import.meta.url), Buffer.from(jpeg[i], "base64"));
  }
} finally {
  await browser.close();
}
