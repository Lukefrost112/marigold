// The licences of everything that is built into the programs, in full, on stdout: node scripts/licences.mjs
// Rust: what the programs are linked from (cargo metadata, without what only builds or tests them). The page: the
// npm packages it is made of. It fails when one has no licence, or one we haven't looked at.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const FINE = /^(MIT|MIT-0|ISC|Apache-2\.0|BSD-[23]-Clause|0BSD|Zlib|Unlicense|CC0-1\.0|Unicode-3\.0|Unicode-DFS-2016|MPL-2\.0|OFL-1\.1|BSL-1\.0|CDLA-Permissive-2\.0|Python-2\.0|CC-BY-4\.0)$/;
const all = new Map(), wrong = [];

/** `MIT OR Apache-2.0`, `(A AND B) OR C`: something in it has to be fine. */
const fine = (l) => l && l.split(/\s+OR\s+|\//).some((part) => part.replace(/[()]/g, "").split(/\s+AND\s+/).every((x) => FINE.test(x.replace(/ WITH .*/, "").trim())));

function add(kind, name, version, licence, dir) {
  const key = `${kind} ${name} ${version}`;
  if (all.has(key)) return;
  if (!fine(licence)) wrong.push(`${key}: ${licence}`);
  const files = existsSync(dir) ? readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f) && !/\.(rs|js|ts|html)$/i.test(f)).sort() : [];
  const texts = files.flatMap((f) => { try { return [readFileSync(join(dir, f), "utf8").trim()]; } catch { return []; } });
  all.set(key, { licence, texts });
}

for (const [manifest, target] of [["Cargo.toml", "x86_64-unknown-linux-musl"], ["remote/Cargo.toml", "x86_64-unknown-linux-musl"], ["app/src-tauri/Cargo.toml", "x86_64-pc-windows-gnu"]]) {
  const m = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", target, "--manifest-path", join(root, manifest)], { maxBuffer: 1 << 28 }));
  const of = new Map(m.packages.map((p) => [p.id, p])), nodes = new Map(m.resolve.nodes.map((n) => [n.id, n]));
  const start = m.packages.filter((p) => p.name === { "Cargo.toml": "marigold-core", "remote/Cargo.toml": "marigold-remote" }[manifest] || (manifest.startsWith("app") && p.name === "marigold")).map((p) => p.id), seen = new Set();
  while (start.length) {
    const id = start.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) start.push(d.pkg);
  }
  for (const id of seen) {
    const p = of.get(id);
    if (p.source) add("crate", p.name, p.version, p.license, dirname(p.manifest_path));
  }
}

const lock = JSON.parse(readFileSync(join(root, "app/package-lock.json"), "utf8")).packages;
for (const [path, p] of Object.entries(lock)) {
  if (!path || p.dev || p.devOptional || p.optional) continue;
  const dir = join(root, "app", path);
  const own = existsSync(join(dir, "package.json")) ? JSON.parse(readFileSync(join(dir, "package.json"), "utf8")) : p;
  add("npm", path.replace(/^.*node_modules\//, ""), p.version, own.license ?? p.license, dir);
}
// Fonts that are files here.
all.set("list of emoji (app/src/data/emoji.json), from emojibase-data 18.0.0", { licence: "MIT", texts: [`MIT License

Copyright (c) Miles Johnson

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`] });
add("font", "Symbols Nerd Font (app/public/NerdSymbols.woff2)", "", "MIT", "");
all.set("file WebView2Loader.dll, from Microsoft's WebView2 SDK", { licence: "BSD-3-Clause", texts: [`Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

   * Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
   * The name of Microsoft Corporation, or the names of its contributors may not be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.`] });

if (wrong.length) throw new Error(`look at these licences first:\n${wrong.join("\n")}`);
const same = new Map();
for (const [key, { licence, texts }] of [...all].sort(([a], [b]) => a.localeCompare(b))) {
  const text = texts.join("\n\n");
  if (!same.has(text)) same.set(text, []);
  same.get(text).push(`${key} (${licence})`);
}
console.log("Marigold is built from these. Thank you to everybody who made them.\n");
for (const [text, who] of same) console.log(`${"=".repeat(100)}\n${who.join("\n")}\n\n${text || "(No licence text comes with it; the licence is the one named above.)"}\n`);
console.error(`${all.size} packages, ${[...all.values()].filter((a) => !a.texts.length).length} without a text of their own`);
