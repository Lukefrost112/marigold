// Draws app/src/shapes/*.svg: node scripts/shapes.mjs. Things in space that turn, seen from a little above, as strips of 96
// pictures side by side, 24 by 24 each, like orbit.svg. What is further away is smaller and fainter; that is all the depth there is.
// Every strip ends where it began. Points fall into five distances, one path for each, so a picture is five things to draw.
import { mkdirSync, writeFileSync } from "node:fs";
const FRAMES = 96, S = 24, TAU = Math.PI * 2;
const n = (v) => +v.toFixed(1);
/** Turned round the upright axis by `a`, then tipped towards you by `tip`. */
const turn = ([x, y, z], a, tip = 0.42) => {
  const x1 = x * Math.cos(a) + z * Math.sin(a), z1 = z * Math.cos(a) - x * Math.sin(a);
  return [x1, y * Math.cos(tip) - z1 * Math.sin(tip), y * Math.sin(tip) + z1 * Math.cos(tip)];
};
const range = (k, f) => Array.from({ length: k }, (_, i) => f(i));

const shapes = {
  // Points spread evenly over a ball (the golden angle).
  globe: { r: 1.5, at: (f) => range(34, (i) => { const y = 1 - (2 * i + 1) / 34, w = Math.sqrt(1 - y * y), a = i * 2.39996; return turn([w * Math.cos(a), y, w * Math.sin(a)], TAU * f); }) },
  // Its edges, as points on them: a quarter turn brings it back to itself.
  cube: { r: 1.35, at: (f) => { const c = 0.62, out = []; for (const [i, j, k] of [[0, 1, 2], [1, 0, 2], [2, 0, 1]]) for (const a of [-c, c]) for (const b of [-c, c]) for (let s = i ? 0 : -1; s <= (i ? 3 : 4); s++) { const p = [0, 0, 0]; p[i] = -c + (2 * c * (s + (i ? 0.5 : 1))) / (i ? 4 : 5); p[j] = a; p[k] = b; out.push(turn(p, (TAU / 4) * f, 0.55)); } return out; } },
  // Two strands round each other, with the steps between them.
  helix: { r: 1.6, at: (f) => range(11, (i) => i / 10 * 2 - 1).flatMap((y, i) => [0, Math.PI].map((p) => turn([0.5 * Math.cos(y * 3.1 + p), y, 0.5 * Math.sin(y * 3.1 + p)], TAU * f, 0.15)).concat(i % 2 ? [] : [turn([0, y, 0], 0, 0.15)])) },
  // A ring that tumbles, and a point that runs round in it.
  ring: { r: 1.5, at: (f) => [...range(22, (i) => { const a = (TAU * i) / 22; return turn([Math.cos(a), Math.sin(a) * Math.cos(TAU * f), Math.sin(a) * Math.sin(TAU * f)], 0.5, 0.3); }), ...range(3, (i) => { const a = TAU * (2 * f - i * 0.035); return turn([0.45 * Math.cos(a), 0, 0.45 * Math.sin(a)], 0, 0.6); })] },
  // Water, from the side: rows of points that a wave goes through.
  wave: { r: 1.4, at: (f) => range(6, (i) => range(7, (j) => { const x = (j - 3) / 3, z = (i - 2.5) / 2.5; return turn([x * 0.74, 0.24 * Math.sin(TAU * f - x * 2.2 - z * 1.6), z * 0.74], 0.6, 0.62); })).flat() },
  // A flower that opens and closes while it turns: two rings of petals.
  bloom: { r: 1.6, at: (f) => { const o = 0.5 - 0.5 * Math.cos(TAU * f); return [[8, 1, 0], [6, 0.62, 0.4]].flatMap(([k, far, off]) => range(k, (i) => [0.4, 0.72, 1].map((l) => { const a = (TAU * i) / k + off, up = (1 - o) * 1.15 + (far < 1 ? 0.35 : 0); return turn([far * l * Math.cos(up) * Math.cos(a), far * l * Math.sin(up) - 0.32 * (1 - o), far * l * Math.cos(up) * Math.sin(a)], (TAU / 2) * f, 0.75); })).flat()).concat([[0, 0, 0.1]]); } },
};
const dir = new URL("../app/src/shapes/", import.meta.url);
mkdirSync(dir, { recursive: true });
for (const [name, { r, at }] of Object.entries(shapes)) {
  const far = Array.from({ length: 5 }, () => "");
  for (let f = 0; f < FRAMES; f++) for (const [x, y, z] of at(f / FRAMES)) {
    const near = Math.max(0, Math.min(0.999, (z + 1) / 2)), k = 1 + (near - 0.5) * 0.16;
    // An empty edge all round: between two pixels of the screen, what touches it shows as a sliver in the next picture.
    const px = S / 2 + x * k * 9.4, py = S / 2 - y * k * 9.4;
    if (px < 1.2 || px > S - 1.2 || py < 1.2 || py > S - 1.2) throw new Error(`${name} leaves its picture: ${px} ${py}`);
    far[Math.floor(near * 5)] += `M${n(f * S + px)} ${n(py)}h0`;
  }
  const paths = far.map((d, i) => d && `<path d="${d}" stroke-width="${n(r * (0.75 + i * 0.16))}" opacity="${[0.16, 0.3, 0.5, 0.75, 1][i]}"/>`).join("");
  writeFileSync(new URL(`${name}.svg`, dir), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${FRAMES * S} ${S}" fill="none" stroke="#000" stroke-linecap="round">${paths}</svg>\n`);
}
