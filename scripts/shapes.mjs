// Draws app/src/shapes/*.svg: node scripts/shapes.mjs. Things in space that turn, seen from a little above, as strips of 96
// pictures side by side, 24 by 24 each, like orbit.svg. Lines, as heavy as those of the icons: at this size a cloud of points is
// only noise on a screen at 100 %. What is further away is thinner and fainter; that is all the depth there is.
// Every strip ends where it began.
import { mkdirSync, writeFileSync } from "node:fs";
const FRAMES = 96, S = 24, TAU = Math.PI * 2, SIZE = 9.4;
/** How near something is, from 0 to 1, in steps: each is a path of its own. */
const STEPS = 4, step = (near) => Math.round(Math.max(0, Math.min(1, near)) * STEPS) / STEPS;
const n = (v) => +v.toFixed(2), short = (v) => String(v).replace(/^(-?)0\./, "$1.");
const range = (k, f) => Array.from({ length: k }, (_, i) => f(i));
/** Turned round the upright axis by `a`, then tipped towards you by `tip`. */
const turn = ([x, y, z], a, tip = 0.42) => {
  const x1 = x * Math.cos(a) + z * Math.sin(a), z1 = z * Math.cos(a) - x * Math.sin(a);
  return [x1, y * Math.cos(tip) - z1 * Math.sin(tip), y * Math.sin(tip) + z1 * Math.cos(tip)];
};
/** A line through what `at` gives from 0 to 1. */
const line = (k, at) => range(k + 1, (i) => at(i / k));

// Each gives the lines of the picture at `f`, from 0 to 1. `near`: as near as this all along, from 0 to 1.
const shapes = {
  // A ball: its edge, and two circles through the poles. Half a turn brings them back.
  globe: (f) => [
    { near: 0.5, p: line(24, (s) => [Math.cos(TAU * s), Math.sin(TAU * s), 0]) },
    ...range(2, (i) => ({ p: line(24, (s) => turn([Math.cos(TAU * s), Math.sin(TAU * s), 0], (TAU / 2) * f + (i * TAU) / 4, 0.4)) })),
  ],
  // A quarter turn brings it back to itself.
  cube: (f) => {
    const c = 0.6, out = [];
    for (const [i, j, k] of [[0, 1, 2], [1, 0, 2], [2, 0, 1]]) for (const a of [-c, c]) for (const b of [-c, c]) {
      const end = (v) => { const p = [0, 0, 0]; p[i] = v; p[j] = a; p[k] = b; return turn(p, (TAU / 4) * f, 0.55); };
      const [p, q] = [end(-c), end(c)];
      // One edge, one weight: that of its middle.
      out.push({ near: (p[2] + q[2]) / 2 + 0.75, p: [p, q] });
    }
    return out;
  },
  // Two strands round each other.
  helix: (f) => [0, Math.PI].map((p) => ({ p: line(18, (s) => { const y = s * 2 - 1, a = y * 3.6 + p; return turn([0.56 * Math.cos(a), y, 0.56 * Math.sin(a)], TAU * f, 0.12); }) })),
  // A planet with a ring that sways, and a moon that runs round on it.
  ring: (f) => {
    const on = (a, r) => { const [x, y, z] = turn([r * Math.cos(a), 0, r * Math.sin(a)], 0, 0.48), b = 0.42 + 0.1 * Math.sin(TAU * f); return [x * Math.cos(b) - y * Math.sin(b), x * Math.sin(b) + y * Math.cos(b), z]; };
    const moon = on(-TAU * f, 0.97);
    return [{ near: 0.5, w: 8, p: [[0, 0, 0], [0, 0, 0]] }, { p: line(24, (s) => on(TAU * s, 0.97)) }, { near: (moon[2] + 1) / 2, w: 4.4, p: [moon, moon] }];
  },
  // Water: three lines one behind the other, and a wave that goes through them.
  wave: (f) => range(3, (i) => ({ near: [0.1, 0.5, 1][i], p: line(12, (s) => { const x = s * 2 - 1; return [x * (0.8 + i * 0.09), 0.52 - i * 0.52 + 0.24 * Math.sin(TAU * f - x * 3 + i * 0.9), 0]; }) })),
  // A flower that opens and closes while it turns: eight petals.
  bloom: (f) => {
    const up = 0.45 + 0.45 * Math.cos(TAU * f);
    return range(8, (i) => {
      const p = line(1, (s) => { const a = (TAU * i) / 8, l = 0.38 + 0.56 * s; return turn([l * Math.cos(up) * Math.cos(a), l * Math.sin(up) - 0.45 * Math.sin(up), l * Math.cos(up) * Math.sin(a)], (TAU / 4) * f, 1.2); });
      return { near: 0.65 + p[1][2] * 0.4, w: 2.4, p };
    });
  },
};
const dir = new URL("../app/src/shapes/", import.meta.url);
mkdirSync(dir, { recursive: true });
for (const [name, at] of Object.entries(shapes)) {
  const paths = new Map();
  for (let f = 0; f < FRAMES; f++) for (const { near, w, p } of at(f / FRAMES)) {
    const on = p.map(([x, y, z]) => {
      const k = 1 + z * 0.08, px = S / 2 + x * k * SIZE, py = S / 2 - y * k * SIZE;
      // An empty edge all round: between two pixels of the screen, what touches it shows as a sliver in the next picture.
      if (px < 1.3 || px > S - 1.3 || py < 1.3 || py > S - 1.3) throw new Error(`${name} leaves its picture: ${px} ${py}`);
      return [n(f * S + px), n(py)];
    });
    // A line is cut where it goes from one depth into the next.
    const level = (i) => step(near ?? (p[i][2] + p[i + 1][2] + 1.6) / 3.2);
    for (let i = 0, was = -1; i < p.length - 1; was = level(i++)) {
      const l = level(i), key = `${n(0.28 + 0.72 * l)} ${n((w ?? 1.8) * (0.8 + 0.2 * l))}`;
      paths.set(key, (paths.get(key) ?? "") + (l === was ? "" : `M${on[i].join(" ")}`) + `l${on[i + 1].map((v, j) => short(n(v - on[i][j]))).join(" ").replace(" -", "-")}`);
    }
  }
  const drawn = [...paths].sort(([a], [b]) => parseFloat(a) - parseFloat(b)).map(([key, d]) => { const [o, w] = key.split(" "); return `<path d="${d}" stroke-width="${w}" opacity="${o}"/>`; }).join("");
  writeFileSync(new URL(`${name}.svg`, dir), `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${FRAMES * S} ${S}" fill="none" stroke="#000" stroke-linecap="round" stroke-linejoin="round">${drawn}</svg>\n`);
}
