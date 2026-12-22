// Draws the moving pictures of the README from the drawings of the website: node .github/readme/draw.mjs
// A picture on GitHub can't run a script or load a font, so everything that moves is CSS and the letters are inside.
import { readFileSync, writeFileSync } from "node:fs";
const root = new URL("../..", import.meta.url).pathname, out = new URL(".", import.meta.url).pathname;
const page = readFileSync(`${root}site/index.html`, "utf8");
const svgs = page.match(/<svg[\s\S]*?<\/svg>/g), of = (name) => svgs.find((s) => new RegExp(`class="${name}"`).test(s)).replace(/^<svg[^>]*>|<\/svg>$/g, "").replace(/<text class="w2"[\s\S]*?<\/text>/g, "");
const under = page.slice(page.indexOf('class="under"')).match(/<svg[^>]*>([\s\S]*?)<\/svg>/)[1];
const font = (family, file, weight) => `@font-face{font-family:${family};font-weight:${weight};src:url(data:font/woff2;base64,${readFileSync(`${root}site/fonts/${file}`).toString("base64")}) format("woff2")}`;
const sansita = font("Sansita", "sansita-900.woff2", 900), figtree = font("Figtree", "figtree.woff2", "300 900");

const themes = {
  light: "--ground:#dfe2d0;--ink:#252722;--soft:#4d5338;--soil:#252722;--dim:#858b6b",
  dark: "--ground:#2d3029;--ink:#f0f3e0;--soft:#c9cdb3;--soil:#1d1f1a;--dim:#858b6b",
};
const base = `
svg{--p0:#6f8144;--p1:#778a4b;--p2:#687a3e;--fold:#5b6c34;--back:#53632e;--say:#f0f3e0;--needs:#f2b51d;--needs-in:#eaa50f;--needs-fold:#b97f06;--root:#7d8263}
.big{font:900 100px Sansita,Georgia,serif;fill:var(--ink)}
.lab{font:600 27px Figtree,system-ui,sans-serif;fill:var(--ink)} .lab .s{font-weight:400;fill:var(--soft)}
.k{fill:var(--back)}
.p .a{fill:var(--p0);stroke:var(--back);stroke-width:2.5} .p.t1 .a{fill:var(--p1)} .p.t2 .a{fill:var(--p2)}
.p .b{fill:var(--fold);opacity:.3} .p .c{fill:none;stroke:var(--back);stroke-width:2.5;stroke-linecap:round;opacity:.8}
.p text{font-family:Sansita,Georgia,serif;font-weight:900;fill:var(--say)}
.p .lit .a{fill:var(--needs);stroke:var(--needs-fold)} .p .lit .b{fill:var(--needs-in);opacity:.8} .p .lit .c{stroke:var(--needs-fold)} .p .lit text{fill:#252722}
.heart circle{fill:#46541f} .heart use{stroke:#3d4a1a;stroke-width:4} .h0{fill:#62732d} .h1{fill:#728336} .h2{fill:#54642a}
@media (prefers-reduced-motion:no-preference){
.sw{animation:sw var(--t,5s) ease-in-out var(--d,0s) infinite alternate} @keyframes sw{from{transform:rotate(-1.5deg)}to{transform:rotate(1.7deg)}}
}`;
const fl = page.match(/<path id="fl"[^>]*>/)[0]; // one petal of the middle
const save = (name, w, h, css, body) => { for (const [theme, vars] of Object.entries(themes)) { const s = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}"><style>${base}${css}svg{${vars}}</style><clipPath id="r"><rect width="${w}" height="${h}" rx="26"/></clipPath><g clip-path="url(#r)">${body}</g></svg>`; writeFileSync(`${out}${name}-${theme}.svg`, s); console.log(name, theme, Math.round(s.length / 1024), "KB"); } };
const petals = (s, f) => { let i = 0; return s.replace(/<g transform="rotate\((-?[\d.]+)\)">(<g class="p[\s\S]*?<\/g>)<\/g>/g, (_, turn, p) => f(+turn, p, i++)); };
const wind = (i) => `--t:${(4.2 + (i * 7 % 5) * .45).toFixed(2)}s;--d:-${(i * 1.7 % 6).toFixed(1)}s`;

// ---------- 1. The flower. One petal is yellow, always one, and it isn't always the same.
{
  const f = of("flower"), yes = /<text class="[^"]*yes[^"]*"[\s\S]*?<\/text>/.exec(f)[0].replace(/class="[^"]*"/, ""), turn = 7, order = [176, 206, 146], round = turn * order.length;
  const hero = petals(f, (at, p, i) => {
    const shapes = p.match(/<path[^>]*>/g).join(""), not = (/<text class="[^"]*not[^"]*"[\s\S]*?<\/text>/.exec(p) ?? /<text class="w1"[\s\S]*?<\/text>/.exec(p))[0].replace(/class="[^"]*"/, ""), n = order.indexOf(at);
    const lit = n < 0 ? "" : `<g class="lit l${n}">${shapes}${at === 176 ? yes : `<g transform="scale(.84)">${yes}</g>`}</g>`, tone = i % 3;
    return `<g transform="rotate(${at})"><g class="sw" style="${wind(i)}"><g class="p t${tone} open" style="animation-delay:${(.1 + i * .07).toFixed(2)}s">${shapes}${not}${lit}</g></g></g>`;
  });
  const share = 100 / order.length, css = `.lit{opacity:0} .l0{opacity:1}
@media (prefers-reduced-motion:no-preference){
.open{animation:open .9s cubic-bezier(.3,1.5,.5,1) backwards} @keyframes open{from{transform:scale(.5) rotate(-16deg)}}
.lit{animation:lit ${round}s linear infinite} .l1{animation-delay:${turn}s} .l2{animation-delay:${turn * 2}s}
.l0{animation-name:lit0} @keyframes lit{0%{opacity:0}2%,${share.toFixed(2)}%{opacity:1}${(share + 2).toFixed(2)}%,100%{opacity:0}} @keyframes lit0{0%,${share.toFixed(2)}%{opacity:1}${(share + 2).toFixed(2)}%,98%{opacity:0}100%{opacity:1}}
}`;
  const say = (x, y, size, lines) => lines.map((l, i) => `<text class="big" x="${x}" y="${y + i * size * .98}" style="font-size:${size}px">${l}</text>`).join("");
  save("flower", 1280, 660, sansita + css, `<rect width="1280" height="660" style="fill:var(--ground)"/><g transform="translate(958 418) scale(.86)">${hero}</g>${say(52, 114, 86, ["The yellow", "one needs", "you."])}`);
  save("flower-phone", 720, 960, sansita + css, `<rect width="720" height="960" style="fill:var(--ground)"/><g transform="translate(590 742) scale(.86)">${hero}</g>${say(40, 106, 88, ["The yellow", "one needs you."])}`);
}

// ---------- 2. The plant: what runs.
{
  const defs = page.match(/<g id="pt">[\s\S]*?<\/g>/)[0];
  let plant = of("plant").replace(/<rect class="soil"[^>]*>/, "");
  let n = 0;
  plant = plant.replace(/<g class="hp (\w+) (t\d)">/g, (_, state, t) => `<g class="hp ${state} ${t}" style="--n:${n++}">`).replace(/(<g class="head"[^>]*>)([\s\S]*)(<\/g>)(?=\s*(<\/g>)?\s*$)/, "$1<g class=\"sw\" style=\"--t:5.5s\">$2</g>$3");
  const css = `#pt .a{fill:var(--pa);stroke:var(--pl);stroke-width:9} #pt .b{fill:var(--pb);opacity:.4} #pt .c{fill:none;stroke:var(--pl);stroke-width:9;stroke-linecap:round;opacity:.6}
.head{--pa:var(--p0);--pb:var(--fold);--pl:var(--back)} .head .t1{--pa:var(--p1)} .head .t2{--pa:var(--p2)} .head .open{--pa:#cdd3b4;--pl:#97a077;--pb:#aeb692}
.roots path{fill:none;stroke:var(--root);stroke-linecap:round} .run circle{fill:var(--say);offset-rotate:0deg;offset-distance:calc(28% + var(--k)*6% + var(--r)*9%)}
.green .stem,.green .shoot{fill:none;stroke:var(--p2);stroke-width:16;stroke-linecap:round} .green .shoot{stroke-width:10}
.green .rib{fill:none;stroke:var(--p2);stroke-width:5} .green path:not([class]){fill:var(--p0)} .green .cup{fill:var(--p2)} .green .tip{fill:#aebb82}
.under .lab{fill:#f0f3e0} .under .s{fill:#b9bea0}
@media (prefers-reduced-motion:no-preference){
.run circle{animation:along 5s linear calc(var(--k)*1.66s + var(--r)*.5s) infinite backwards} @keyframes along{from{offset-distance:0%;opacity:0}8%,90%{opacity:1}to{offset-distance:100%;opacity:0}}
.hp.done{animation:done 12s cubic-bezier(.3,1.4,.5,1) calc(var(--n)*.12s) infinite backwards} @keyframes done{0%{transform:scale(.01)}6%,96%{transform:none}100%{transform:scale(.01)}}
}`;
  const lab = (x, y, a, b, end) => `<text class="lab" x="${x}" y="${y}"${end ? ' text-anchor="end"' : ""}>${a}<tspan class="s" x="${x}" dy="34">${b}</tspan></text>`;
  save("plant", 1280, 980, sansita + figtree + css, `<defs>${defs}${fl}</defs><rect width="1280" height="980" style="fill:var(--ground)"/><rect y="640" width="1280" height="340" style="fill:var(--soil)"/>
<g transform="translate(212 16) scale(.8)">${plant}</g>
<text class="big" x="52" y="122" style="font-size:86px">See what<tspan x="52" dy="84">really</tspan><tspan x="52" dy="84">runs.</tspan></text>
${lab(945, 180, "A workflow", "33 of 48 agents are done")}${lab(384, 420, "A helper", "checks the plot code", true)}${lab(945, 462, "Another helper", "does a hand calculation")}
<g class="under">${lab(455, 880, "npm run preview", "running for 21 min", true)}${lab(990, 850, "tail -f run.log", "running for 1 min")}</g>`);
}

// ---------- 3. The window closes, and what is under it works on.
{
  const css = `.big{font-size:88px} .under .roots path{fill:none;stroke:var(--root);stroke-linecap:round} .under circle{fill:#f0f3e0} .run circle{offset-rotate:0deg;offset-distance:calc(28% + var(--k)*6% + var(--r)*9%)}
.bulb path{fill:var(--root)} .under text{font:600 18px Figtree,system-ui,sans-serif;fill:#f0f3e0;text-anchor:middle} .under .w{font-weight:400;font-size:16px;fill:#b9bea0}
.win{fill:#fdfdfa} .bar{fill:#d9ddcb} .ln{fill:#dcdfce} .pick{fill:#eceee2} .ic{fill:#6f8144}
.lid{transform-origin:0 262px}
@media (prefers-reduced-motion:no-preference){
.run circle{animation:along 4.5s linear calc(var(--k)*1.5s + var(--r)*.5s) infinite backwards} @keyframes along{from{offset-distance:0%;opacity:0}8%,90%{opacity:1}to{offset-distance:100%;opacity:0}}
.lid{animation:lid 12s cubic-bezier(.6,0,.2,1) infinite} @keyframes lid{0%,30%{transform:none;opacity:1}37%{transform:scale(.94,.012);opacity:1}38.5%,88%{transform:scale(.94,.012);opacity:0}89%{transform:scale(.94,.012);opacity:1}96%,100%{transform:none;opacity:1}}
.bulb{animation:beat 2.6s ease-in-out infinite alternate} @keyframes beat{from{transform:scale(.97) rotate(-2deg)}to{transform:scale(1.05) rotate(2deg)}}
}`;
  const row = (y, w, pick) => `${pick ? `<rect class="pick" x="10" y="${y - 9}" width="122" height="36" rx="9"/>` : ""}<rect class="ic" x="18" y="${y}" width="18" height="18" rx="5"/><rect class="ln" x="44" y="${y + 1}" width="${w}" height="6" rx="3"/><rect class="ln" x="44" y="${y + 12}" width="${w * .7}" height="5" rx="2.5"/>`;
  const lid = `<g class="lid"><rect class="bar" width="440" height="262" rx="16"/><rect class="win" x="8" y="24" width="130" height="230" rx="10"/><rect class="win" x="146" y="24" width="286" height="230" rx="10"/><g transform="translate(6 24)">${row(22, 56)}${row(66, 70, true)}${row(110, 48)}${row(154, 62)}</g>
<rect class="ln" x="168" y="52" width="150" height="7" rx="3.5"/><rect class="ln" x="168" y="70" width="190" height="7" rx="3.5"/><rect class="ln" x="168" y="88" width="120" height="7" rx="3.5"/><rect class="pick" x="270" y="116" width="140" height="34" rx="12"/><rect class="ln" x="168" y="168" width="170" height="7" rx="3.5"/><rect class="ln" x="168" y="186" width="110" height="7" rx="3.5"/><rect class="pick" x="160" y="212" width="258" height="32" rx="12"/></g>`;
  save("closed", 1280, 660, sansita + figtree + css, `<rect width="1280" height="660" style="fill:var(--soil)"/><text class="big" x="52" y="232" style="fill:var(--dim)">Close the<tspan x="52" dy="86">window.</tspan></text><text class="big" x="52" y="410" style="fill:#f0f3e0">They keep<tspan x="52" dy="86">working.</tspan></text>
<g transform="translate(752 30)">${lid}</g><g class="under" transform="translate(705 292) scale(.955)">${under}</g>`);
}

// ---------- 4. The last flower: now it needs you.
{
  const css = `.p .a,.p.t1 .a,.p.t2 .a{fill:var(--needs);stroke:var(--needs-fold)} .p .b{fill:var(--needs-in);opacity:.8} .p .c{stroke:var(--needs-fold)} .p text{fill:#252722} .p .not{display:none}
.k{fill:#cf920c} .heart circle{fill:#8f6205} .heart use{stroke:#7d5503} .h0{fill:#d3940b} .h1{fill:#e2a313} .h2{fill:#b87e06}
.em{fill:var(--needs)} .light{stroke:#252722;stroke-width:5.5px;paint-order:stroke fill;stroke-linejoin:round}`;
  const bloom = petals(of("bloom"), (at, p, i) => `<g transform="rotate(${at})"><g class="sw" style="${wind(i)}">${p}</g></g>`);
  save("needs-you", 1280, 640, sansita + css, `<rect width="1280" height="640" style="fill:var(--ground)"/><defs>${fl}</defs><g transform="translate(640 712) scale(.8)">${bloom}</g><text class="big" x="640" y="128" text-anchor="middle" style="font-size:118px">Now it <tspan class="em light">needs you.</tspan></text>`);
}
