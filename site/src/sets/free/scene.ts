// What each song lights the opening's scene with (src/scene/): the colour the icon and the room
// take, and its highlight. The design's own picks, brighter than the songs'
// `colour`, which has text to keep readable.
export const lights: Record<string, { dye: string; glaze: string }> = {
  "she-dreams-in-blue": { dye: "#5497ef", glaze: "#ffebbf" },
  "california-lullabye": { dye: "#ff7439", glaze: "#ffe6a5" },
  "invisible-light": { dye: "#7773f5", glaze: "#c6dfff" },
  "watching-seabirds-soar": { dye: "#2ac8c0", glaze: "#c8f4e3" },
  origami: { dye: "#f4b52c", glaze: "#fff2c3" },
  "in-this-moment": { dye: "#cf8974", glaze: "#ffead4" },
};
