// Draws app/src/orbit.svg: node scripts/orbit.mjs. Three equal masses that follow each other along a figure of eight, a real
// answer to the three-body problem (Moore 1993; Chenciner and Montgomery 2000), worked out here from Newton's gravity.
// 96 pictures side by side, 24 by 12 each: the app moves the strip on by one picture at a time. Every picture has an empty edge:
// between two pixels of the screen, what touches it shows as a sliver in the next one.
import { writeFileSync } from "node:fs";
const FRAMES = 96, W = 24, H = 12, SCALE = 7.9, PERIOD = 6.32591398, SUB = 100;
const pull = (s) => {
  const a = [0, 0, 0, 0, 0, 0];
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) if (i !== j) {
    const x = s[2 * j] - s[2 * i], y = s[2 * j + 1] - s[2 * i + 1], r = Math.hypot(x, y) ** 3;
    a[2 * i] += x / r;
    a[2 * i + 1] += y / r;
  }
  return [...s.slice(6), ...a];
};
const add = (s, k, m) => s.map((v, i) => v + k[i] * m);
const start = [0.97000436, -0.24308753, -0.97000436, 0.24308753, 0, 0, 0.466203685, 0.43236573, 0.466203685, 0.43236573, -0.93240737, -0.86473146];
const h = PERIOD / FRAMES / SUB, at = [];
let s = start;
for (let n = 0; n < FRAMES * SUB; n++) {
  if (n % SUB === 0) at.push(s);
  const a = pull(s), b = pull(add(s, a, h / 2)), c = pull(add(s, b, h / 2)), d = pull(add(s, c, h));
  s = s.map((v, i) => v + (h / 6) * (a[i] + 2 * b[i] + 2 * c[i] + d[i]));
}
if (Math.hypot(...s.map((v, i) => v - start[i])) > 1e-4) throw new Error("it does not come back to where it began");
// Behind each: where it was one, two, three and four pictures ago, fainter and smaller. A line of no length with round ends is a dot.
const paths = [4, 3, 2, 1, 0].map((ago) => {
  const d = at.flatMap((_, f) => [0, 1, 2].map((i) => {
    const p = at[(f - ago * 1.35 + FRAMES * 2 | 0) % FRAMES];
    return `M${+(f * W + W / 2 + p[2 * i] * SCALE).toFixed(2)} ${+(H / 2 - p[2 * i + 1] * SCALE).toFixed(2)}h0`;
  })).join("");
  return `<path d="${d}" stroke-width="${+(4.3 * (1 - ago * 0.09)).toFixed(2)}" opacity="${ago ? +(0.36 - ago * 0.065).toFixed(3) : 1}"/>`;
});
writeFileSync(new URL("../app/src/orbit.svg", import.meta.url), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${FRAMES * W} ${H}" fill="none" stroke="#000" stroke-linecap="round">${paths.join("")}</svg>\n`);
