(() => {
  const $ = (q, r = document) => r.querySelector(q), all = (q, r = document) => [...r.querySelectorAll(q)];
  const f = (s) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`, name = document.title, born = Date.now();
  const ask = $(".ask"), still = $(".still"), last = $(".last"), pin = $(".pin"), note = $(".last .in > p"), line = note.textContent;
  // The clock: it runs from when you came until you answer.
  let since = born, took = 0;
  const tick = () => {
    const s = Math.floor((Date.now() - since) / 1000);
    if (!took) { all(".t").forEach((e) => (e.textContent = f(s))); document.title = `(${f(s)}) shopfront needs you`; }
    all(".go-on").forEach((e) => (e.textContent = f(+e.dataset.s + Math.floor((Date.now() - born) / 1000))));
  };
  setInterval(tick, 250); tick();
  // The note: away while the question itself is in sight, here or in the window, and before the last screen.
  const turns = $(".turns"), list = $(".list"), row = $(".row"), card = $(".card"), now = $(".now"), words = $("span", still), asks = words.innerHTML, small = matchMedia("(max-width: 860px)"), moves = matchMedia("(prefers-reduced-motion: no-preference)");
  let told = 0;
  const place = () => { const y = scrollY, h = innerHeight, w = turns.getBoundingClientRect(); still.hidden = (!!took && !told) || y < pin.offsetTop + pin.offsetHeight - h * .25 || (w.top < h * .6 && w.bottom > h * .5 && !told) || last.getBoundingClientRect().top < h; };
  const leave = () => { told = setTimeout(() => { if (still.matches(":hover") || still.contains(document.activeElement)) return leave(); told = 0; place(); setTimeout(() => { if (!told) { still.classList.remove("told"); words.innerHTML = asks; } }, 400); }, 2500); };

  // The window. Calm at first; when you have it in front of you the row turns yellow and goes to the top. Press it, and it asks.
  const lines = { yellow: "Press the yellow one.", asked: "It asks here, with the whole command.", done: "Nothing is yellow, so nothing is waiting." };
  let state = "calm", runs = [];
  const set = (s) => {
    state = turns.dataset.s = s; runs.forEach((a) => a.cancel()); runs = [];
    now.hidden = s === "calm"; now.textContent = s === "yellow" && small.matches ? lines.asked : lines[s] ?? "";
    if (s === "done") { const b = document.createElement("button"); b.textContent = "Ask again"; b.onclick = () => { $("[data-again]").click(); setTimeout(() => (small.matches ? $("button", card) : row).focus({ preventScroll: true })); }; now.append(" ", b); }
    row.tabIndex = s === "yellow" ? 0 : -1;
  };
  const wake = () => {
    set("yellow"); if (small.matches || !moves.matches) return;
    // It fades in where shopfront stands in the calm list, then rises while the others make room: 152 of the picture's 1700.
    const ease = "cubic-bezier(.2, 0, 0, 1)", rest = $(".rest", list), rise = { duration: 560, delay: 190, easing: ease, fill: "backwards" };
    runs = [row.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150, fill: "backwards" }), row.animate([{ transform: "translateY(773%)" }, { transform: "none" }], rise), rest.animate([{ transform: "none" }, { transform: "translateY(8.9412%)" }], rise)];
  };
  list.hidden = card.hidden = false; set(moves.matches ? "calm" : "yellow");
  const see = () => { if (state !== "calm") return; const r = turns.getBoundingClientRect(), h = innerHeight; if (r.top + r.height * (small.matches ? .5 : .8) < h || r.top < h * .12) { state = "soon"; setTimeout(() => state === "soon" && wake(), 500); } };
  row.onclick = () => { set("asked"); $("#wants").focus({ preventScroll: true }); };
  card.onclick = (e) => { const b = e.target.closest("[data-b]"); if (b) { $(`[data-a="${b.dataset.b}"]`).click(); setTimeout(() => $("button", now)?.focus({ preventScroll: true })); } };
  addEventListener("keydown", (e) => {
    if (state !== "asked" || e.ctrlKey || e.metaKey || e.altKey) return; const r = card.getBoundingClientRect();
    if (e.key === "Escape" && card.contains(document.activeElement)) { set("yellow"); row.focus({ preventScroll: true }); }
    else if (/^[123]$/.test(e.key) && r.top > 0 && r.bottom < innerHeight) $(`[data-b="${e.key}"]`).click();
  });
  new MutationObserver(() => {
    const got = ask.classList.contains("answered"); if (got === !!took) return;
    if (got) { took = Math.max(1, Math.floor((Date.now() - since) / 1000)); document.title = name; note.textContent = `You kept shopfront waiting for ${f(took)}. Open your Linux (Ubuntu, Debian…) from the Start menu and paste:`; $(".done p").textContent += ` You took ${f(took)}.`; }
    else { took = 0; since = Date.now(); note.textContent = line; tick(); clearTimeout(told); told = 0; still.classList.remove("told"); words.innerHTML = asks; }
    const w = turns.getBoundingClientRect(); if (got) set("done"); else if (!moves.matches) set("yellow"); else if (w.top < innerHeight && w.bottom > 0) wake(); else set("calm");
    place();
  }).observe(ask, { attributes: true, attributeFilter: ["class"] });
  // Answered in the note: it says so where the finger is, and goes.
  still.onclick = (e) => {
    const c = e.target.closest("button")?.dataset.c; if (!c) return;
    if (c === "0") { $("[data-again]").click(); return setTimeout(() => $("button", still).focus({ preventScroll: true })); }
    told = 1; $(`[data-a="${c}"]`).click(); still.classList.add("told");
    words.textContent = `shopfront ${c === "1" ? "pushes" : "doesn’t push"}. You took ${f(Math.max(1, Math.floor((Date.now() - since) / 1000)))}.`; (e.detail ? document.activeElement : null)?.blur?.(); if (!e.detail) $('[data-c="0"]', still).focus({ preventScroll: true }); leave();
  };
  addEventListener("scroll", () => { place(); see(); }, { passive: true }); addEventListener("resize", () => { place(); see(); }); place(); see();

  // What the maker typed: each is a petal, yellow until it got what it asked for.
  if (!matchMedia("(prefers-reduced-motion: no-preference)").matches) return;
  const box = $(".yos"), items = all("li", box), n = items.length, wide = matchMedia("(min-width: 861px)");
  items.forEach((li) => { const q = $("q", li); q.setAttribute("aria-label", q.textContent); q.textContent = q.textContent.replace(/^yo /, ""); });
  const petal = (i) => `<g transform="rotate(${-30 * i})"><g class="w"><g class="p t${i % 3}${i < n ? " you" : ""}">${$("#pt").innerHTML}<text y="66">yo</text></g></g></g>`;
  $(".yf").innerHTML = `<svg viewBox="-780 -780 1560 1560"><g class="r"><g class="u">${[...Array(12)].map((_, i) => `<g transform="rotate(${30 * i + 15}) scale(.95)">${$("#pt").innerHTML}</g>`).join("")}</g>${[...Array(12)].map((_, k) => petal((k + 6) % 12)).join("")}</g></svg>`;
  $(".yf .r").append($(".flower .heart").cloneNode(true)); box.classList.add("turning");
  const r = $(".yf .r"), petals = all(".yf .w"), order = [...Array(12)].map((_, i) => petals[(i + 6) % 12]);
  const lay = () => all(".yf .p text").forEach((t) => t.setAttribute("transform", `translate(505 0) rotate(${wide.matches ? 180 : 90})`)); lay(); wide.addEventListener("change", lay);
  const clamp = (x) => Math.min(1, Math.max(0, x)), soft = (t) => t * t * (3 - 2 * t); let at = 0, was = "";
  const beat = () => {
    requestAnimationFrame(beat);
    const b = box.getBoundingClientRect(); if (b.bottom < -50 || b.top > innerHeight + 50) return;
    const x = clamp(-b.top / (b.height - innerHeight)) * n, i = Math.min(n - 1, Math.floor(x)), k = x - i, got = k > .34;
    const to = i + (i < n - 1 ? soft(clamp((k - .74) / .26)) : 0); at += (to - at) * .16;
    r.setAttribute("transform", `rotate(${((wide.matches ? 180 : 270) + at * 30 + Math.sin(performance.now() / 1400) * .7).toFixed(2)})`);
    const show = i < n - 1 && k > .87 ? i + 1 : i, now = `${show} ${i} ${got}`; if (now === was) return; was = now;
    items.forEach((li, j) => { li.classList.toggle("on", j === show); li.classList.toggle("got", j < i || (j === i && got)); });
    order.forEach((w, j) => w.classList.toggle("answered", j < i || (j === i && got)));
  };
  requestAnimationFrame(beat);
})();

(() => {
  const $ = (q, r = document) => r.querySelector(q), moves = matchMedia("(prefers-reduced-motion: no-preference)");
  const flower = $(".flower"), first = $(".first"), ask = $(".ask"), last = $(".last");

  const root = document.documentElement, clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), part = (x, a, b) => clamp((x - a) / (b - a)), soft = (t) => t * t * (3 - 2 * t);
  const turnOf = (g) => parseFloat(g.getAttribute("transform").slice(7));
  const pin = $(".pin"), cam = document.createElementNS("http://www.w3.org/2000/svg", "g");

  if (moves.matches) {
    // ---------- What is alive. Every petal hangs on a spring: the wind, your mouse and your scrolling push it, and it swings back.
    const spring = (o, to, dt, stiff = 60, damp = 7) => { o.v += ((to - o.x) * stiff - o.v * damp) * dt; o.x += o.v * dt; return o.x; };
    const bloomer = (svg) => ({ svg, petals: [...svg.querySelectorAll(".p")].map((p) => ({ p, turn: turnOf(p.parentNode), a: { x: 0, v: 0 }, s: { x: 0, v: 0 }, open: 1 })), ring: [...svg.querySelectorAll(".k")].map((k) => ({ k, turn: turnOf(k) })), heart: $(".heart", svg), hold: 0 });
    const big = bloomer(flower), end = bloomer($(".bloom"));
    cam.append(...[...flower.childNodes].filter((n) => n.nodeName !== "defs")); flower.append(cam);
    const yellow = big.petals.find(({ p }) => p.classList.contains("you"));
    big.petals.filter((q) => q !== yellow).forEach((q, i) => (q.nth = i));
    const loose = big.petals.length - 1;

    let still = false, push = 0, lastY = scrollY, mouse = null;
    const wind = $(".wind"); wind.hidden = false;
    wind.addEventListener("click", () => { still = !still; root.classList.toggle("calmed", still); wind.textContent = still ? "Let it blow" : "Stop the wind"; });
    addEventListener("pointermove", (e) => { if (e.pointerType === "mouse") mouse = { x: e.clientX, y: e.clientY, go: Math.min(1, (mouse?.go ?? 0) + Math.hypot(e.movementX, e.movementY) / 90) }; }, { passive: true });
    const gust = (t, at) => still ? 0 : (Math.sin(t * 1.1 - at * 1.3) + .6 * Math.sin(t * 1.9 + at * 2.1)) * (.75 + .45 * Math.sin(t * .31));

    root.classList.add("on");
    // It opens when the page does.
    const born = performance.now(), fresh = scrollY < 200;
    if (fresh) {
      flower.classList.add("counting"); big.petals.forEach((q) => (q.s.x = -.9));
      setTimeout(() => { flower.classList.add("said"); flower.classList.remove("counting"); setTimeout(() => flower.classList.remove("said"), 2800); }, 60);
    }

    const sway = (f, t, dt, more) => {
      const box = f.svg.getScreenCTM(); if (!box) return;
      const mx = mouse && (mouse.x - box.e) / box.a, my = mouse && (mouse.y - box.f) / box.a, near = mouse && Math.hypot(mx, my) < 760 && Math.hypot(mx, my) > 60 ? Math.atan2(my, mx) * 180 / Math.PI : null;
      f.petals.forEach((q, i) => {
        if (q.p.dataset.off) return;
        const at = q.turn * Math.PI / 180; let to = gust(t, at) * 1.3 + push, big = 0;
        if (near !== null) { const d = ((q.turn - near + 540) % 360) - 180, n = Math.exp(-(d * d) / 700) * mouse.go; to += Math.sign(d || 1) * n * 5; big = n * .035; }
        const m = more(q, i);
        const angle = spring(q.a, to * (m.free ?? 1), dt) + (m.angle ?? 0), size = 1 + spring(q.s, big + (m.size ?? 0), dt, 90, 9);
        q.p.style.transform = `${m.away ?? ""} rotate(${angle.toFixed(2)}deg) scale(${Math.max(.02, size).toFixed(4)}, ${Math.max(.02, size * (m.thin ?? 1)).toFixed(4)})`;
        q.p.style.opacity = m.fade ?? "";
      });
      if (f.heart) f.heart.style.transform = `rotate(${(gust(t, 0) * -1.1 - push * .6).toFixed(2)}deg)`;
    };

    // ---------- The stage: petals off, into the yellow one, the question.
    const lead = [$(".first h1"), $(".about"), $(".top")], q = $(".q"); let staged = false, shown = 0;
    // The height of the stage and not of the screen: on a phone that one changes while you scroll, when the browser's bars come and go.
    const high = () => first.offsetHeight, room = () => pin.offsetHeight - high(), stand = .86;
    const probe = document.createElement("div"); probe.className = "probe"; document.body.append(probe); let across = 0;
    const setStage = () => { if (innerWidth === across && matchMedia("(pointer: coarse)").matches) return; across = innerWidth; staged = (probe.offsetHeight || innerHeight) >= (innerWidth > 860 ? 600 : 620); root.classList.toggle("stage", staged); if (!staged) { cam.style.transform = ""; ask.style.opacity = ""; q.style.transform = ""; lead.forEach((e) => (e.style.opacity = e.style.transform = "", e.style.visibility = "")); } };
    setStage(); addEventListener("resize", setStage);
    const stage = (t, dt) => {
      const to = staged ? clamp((scrollY - pin.offsetTop) / room()) : 0; shown += (to - shown) * Math.min(1, dt * 11); if (Math.abs(to - shown) < .0004) shown = to;
      const off = part(shown, 0, .4), fly = soft(part(shown, .36, .72)), read = part(shown, .6, .74);
      sway(big, t, dt, (p) => {
        const wait = fresh && t * 1000 - born < 80 + (p.nth ?? 11) * 95 ? -.9 : 0;
        if (p === yellow) return { size: wait, free: 1 - fly };
        const k = clamp(off * (loose + 1.5) - p.nth), e = k * k, at = p.turn * Math.PI / 180;
        return { size: wait, away: k ? `translate(${(1300 * Math.sin(at) * e + 60 * Math.sin(Math.PI * k)).toFixed(1)}px, ${(1300 * Math.cos(at) * e).toFixed(1)}px) rotate(${(90 * e + 14 * Math.sin(k * 9)).toFixed(1)}deg)` : "", fade: k > .75 ? String((1 - k) * 4) : "" };
      });
      big.ring.forEach(({ k, turn }) => { k.style.transform = `rotate(${(turn + gust(t, turn) * .5 + push * .5).toFixed(2)}deg) scale(${(1 - .75 * off).toFixed(3)})`; k.style.opacity = off > .6 ? String((1 - off) / .4) : ""; });
      if (!staged) return;
      // From where the petal is to the middle of the screen, growing until it is the screen. On a phone its tip points up.
      const svg = flower.getScreenCTM(), tall = high(), wide = innerWidth > tall, th = yellow.turn * Math.PI / 180, R = 480, P = [R * Math.cos(th), R * Math.sin(th)];
      const Q = [((wide ? .46 : .5) * innerWidth - svg.e) / svg.a, (.5 * tall - svg.f) / svg.a], s = Math.max((wide ? tall : innerWidth) * 1.32, wide ? innerWidth * .64 : tall * 1.25) / 348 / svg.a;
      const mix = (a, b) => a + (b - a) * fly;
      cam.style.transform = fly ? `translate(${mix(P[0], Q[0]).toFixed(2)}px, ${mix(P[1], Q[1]).toFixed(2)}px) rotate(${(((wide ? 180 : 270) - yellow.turn) * fly).toFixed(3)}deg) scale(${Math.pow(s, fly).toFixed(4)}) translate(${(-P[0]).toFixed(2)}px, ${(-P[1]).toFixed(2)}px)` : "";
      yellow.p.querySelectorAll("text, .c").forEach((e) => (e.style.opacity = fly ? String(1 - part(fly, .1, .45)) : ""));
      $(".b", yellow.p).style.opacity = fly ? String(.8 - .62 * fly) : "";
      lead.forEach((e, i) => { const g = part(shown, .36 + i * .015, .46 + i * .015); e.style.opacity = g ? String(1 - g) : ""; e.style.transform = g ? `translateY(${-40 * g}px)` : ""; e.style.visibility = g === 1 ? "hidden" : ""; });
      ask.style.opacity = String(read); q.style.transform = read < 1 ? `translateY(${((1 - soft(read)) * 70).toFixed(1)}px)` : "";
      ask.toggleAttribute("data-here", read > .6);
    };
    const toQuestion = (how) => scrollTo({ top: pin.offsetTop + room() * stand, behavior: how });
    // With Tab you come to it as well.
    ask.addEventListener("focusin", () => { if (staged && (shown < .72 || scrollY > pin.offsetTop + room())) toQuestion("instant"); });
    flower.addEventListener("click", (e) => { if (e.target.closest(".you") && staged && !first.classList.contains("answered")) { e.stopImmediatePropagation(); toQuestion("smooth"); } });

    // ---------- The plant blooms from the top down as you pass it, and its roots go down with you.
    const scene = $(".scene"), plant = $(".plant"), g = (tag, box) => { const n = document.createElementNS("http://www.w3.org/2000/svg", "g"); n.setAttribute("class", tag); n.append(...box.childNodes); box.append(n); return n; };
    const head = $(".head"), petals = [...head.querySelectorAll(".hp")].map((p, i) => ({ p, i, s: { x: 0, v: 0 }, done: p.classList.contains("done") }));
    const headIn = g("sw", head), leaves = [...plant.querySelectorAll(".green > g:not(.head)")].map((el, i) => ({ y: +/translate\([\d.]+ ([\d.]+)/.exec(el.getAttribute("transform"))[1], bud: el.classList.contains("bud"), in: g("sw", el), s: { x: 0, v: 0 }, i }));
    const line = (p) => { const l = p.getTotalLength(); p.style.strokeDasharray = `${l} ${l}`; return { p, l, y: p.getPointAtLength(0).y + (p.getAttribute("stroke-width") < 6 ? 110 : 0) }; };
    const roots = [...plant.querySelectorAll(".roots path")].map(line), tags = [...scene.querySelectorAll(".tags li")], count = $("[data-count]"), runs = $(".run", plant);
    const inView = (r) => r.bottom > -80 && r.top < innerHeight + 80;
    const grow = (t, dt) => {
      const r = plant.getBoundingClientRect(); if (!inView(r)) return;
      const u = r.width / 1440, seen = (innerHeight * .82 - r.top) / u; // how far down the plant you have come, in its own units
      const n = clamp((seen - 130) / 330) * 48; let done = 0;
      petals.forEach((q) => { const here = q.i < n; if (here && q.done) done++; const x = spring(q.s, here ? 1 : 0, dt, 110, 11); q.p.style.transform = `scale(${Math.max(.01, x).toFixed(3)}) rotate(${((1 - x) * 40 + gust(t, q.i * .4) * .9).toFixed(2)}deg)`; });
      const words = String(done); if (count.textContent !== words) count.textContent = words;
      headIn.style.transform = `rotate(${(gust(t, 1) * 1.4 + push * .5).toFixed(2)}deg)`;
      leaves.forEach((q) => { const x = spring(q.s, seen > q.y + (q.bud ? 40 : 10) ? 1 : 0, dt, 70, 9); q.in.style.transform = `rotate(${(gust(t, q.i * 1.7) * (q.bud ? 2.4 : 1.8) + push * .8 + (1 - x) * (q.i % 2 ? 30 : -30)).toFixed(2)}deg) scale(${Math.max(.01, x).toFixed(3)})`; });
      roots.forEach(({ p, l, y }) => { const k = clamp((seen - y - 20) / (l * .9)); p.style.strokeDashoffset = (l * (1 - k)).toFixed(1); p.style.opacity = k ? "" : "0"; });
      runs.style.opacity = String(part(seen, 1000, 1120));
      tags.forEach((e) => { const k = innerWidth > 1240 ? part(innerHeight * .9 - e.getBoundingClientRect().top, 0, innerHeight * .12) : 1; e.style.opacity = k < 1 ? String(k) : ""; });
    };

    // ---------- The window closes; what is under it works on.
    const under = $(".under"), lid = $(".lid"), wires = [...under.querySelectorAll(".roots path")].map(line), bulbs = [...under.querySelectorAll(".bulb")]; let shut = 0;
    const close = (t, dt) => {
      const r = under.getBoundingClientRect(); if (!inView(r)) return;
      const to = part(innerHeight * .4 - r.top, 0, innerHeight * .3); shut += (to - shut) * Math.min(1, dt * 11);
      lid.style.transform = `scale(${(1 - .08 * shut).toFixed(4)}, ${(1 - .985 * soft(shut)).toFixed(4)})`; lid.style.opacity = shut > .92 ? String((1 - shut) / .08) : "";
      wires.forEach(({ p, l }, i) => { const k = part(innerHeight * .95 - r.top, i * 12, innerHeight * .5 + i * 12); p.style.strokeDashoffset = (l * (1 - k)).toFixed(1); });
      bulbs.forEach((b, i) => { b.style.transform = `scale(${(1 + (still ? 0 : .045 * Math.sin(t * 2.4 + i * 2))).toFixed(4)}) rotate(${(gust(t, i * 2) * 1.6).toFixed(2)}deg)`; });
    };

    // ---------- The window comes nearer as you reach it. What happens in it: further up.
    const turns = $(".turns");
    const turn = () => { const r = turns.getBoundingClientRect(); if (inView(r)) turns.style.transform = `scale(${(.9 + .1 * soft(part(-r.top, -innerHeight, -innerHeight * .4))).toFixed(4)})`; };

    // ---------- The petals beside what it needs, and the last flower.
    const marks = [...document.querySelectorAll(".leaf")].map((el, i) => ({ el, i, s: { x: 0, v: 0 } }));
    const mark = (t, dt) => marks.forEach((q) => { const r = q.el.parentNode.getBoundingClientRect(); if (!inView(r)) return; const x = spring(q.s, r.top < innerHeight * .86 ? 1 : 0, dt, 80, 8); q.el.style.transform = `rotate(${((1 - x) * -110 + gust(t, q.i) * 2.6 + push).toFixed(2)}deg) scale(${Math.max(.01, x).toFixed(3)})`; });
    let opened = 0;
    const finish = (t, dt) => {
      const r = last.getBoundingClientRect(); if (!inView(r)) return;
      const to = part(innerHeight * .75 - r.top, 0, innerHeight * .6); opened += (to - opened) * Math.min(1, dt * 9);
      const up = (turn) => ((270 - turn + 540) % 360) - 180, e = soft(opened);
      sway(end, t, dt, (q) => ({ angle: up(q.turn) * (1 - e) * .92, size: -.55 * (1 - e), thin: .55 + .45 * e }));
      end.ring.forEach(({ k, turn }) => { k.style.transform = `rotate(${(turn + up(turn) * (1 - e) * .92 + gust(t, turn) * .5).toFixed(2)}deg) scale(${(.45 + .55 * e).toFixed(3)})`; });
    };

    // About 60 pictures a second, also on a faster screen; none while the page isn't seen.
    let was = 0;
    const beat = (now) => {
      requestAnimationFrame(beat);
      if (now - was < 14) return;
      const dt = Math.min(.033, (now - was) / 1000), t = now / 1000; was = now;
      const v = scrollY - lastY; lastY = scrollY; push += (clamp(v * .09, -7, 7) - push) * .16; if (mouse) mouse.go *= .95;
      if (scrollY < pin.offsetTop + pin.offsetHeight) stage(t, dt);
      grow(t, dt); close(t, dt); turn(); mark(t, dt); finish(t, dt);
    };
    requestAnimationFrame(beat);
  }

  // Pluck a petal and it grows back. The yellow one leads to its question.
  flower.addEventListener("click", (e) => {
    const p = e.target.closest(".p"); if (!p || p.dataset.off) return;
    if (p.classList.contains("you") && !first.classList.contains("answered")) return ask.scrollIntoView();
    const swap = () => { const a = $(".w1", p), b = $(".w2", p); if (a && b) { a.style.visibility = "hidden"; b.style.visibility = "visible"; } };
    if (!moves.matches || !p.animate) return swap();
    p.dataset.off = 1;
    const turn = parseFloat(p.parentNode.getAttribute("transform").slice(7)) * Math.PI / 180, x = 1300 * Math.sin(turn), y = 1300 * Math.cos(turn);
    p.animate([{ transform: "none" }, { transform: `translate(${x * .06 + 40}px, ${y * .06}px) rotate(8deg)`, offset: .25 }, { transform: `translate(${x}px, ${y}px) rotate(70deg)` }], { duration: 1100, easing: "cubic-bezier(.5, 0, .8, .6)" }).onfinish = () => {
      swap();
      p.animate([{ transform: "scale(.02)" }, { transform: "none" }], { duration: 1500, delay: 500, fill: "backwards", easing: "cubic-bezier(.2, .7, .2, 1)" }).onfinish = () => delete p.dataset.off;
    };
  });

  // The question. Answered, the petal goes green, here and on the first screen.
  const says = { 1: "shopfront pushes, and works on.", 2: "shopfront pushes, and won’t ask about that again.", 3: "shopfront doesn’t push. Now you can tell Claude what to do instead." };
  // `here`: answered in this place. From elsewhere on the page the focus stays there, or the page would come back to the question.
  const answer = (n, here) => { ask.classList.add("answered"); first.classList.add("answered"); $(".done p").textContent = says[n]; if (here) $(".done h2").focus({ preventScroll: true }); };
  ask.addEventListener("click", (e) => {
    const b = e.target.closest("button"); if (!b) return;
    if (b.dataset.a) return answer(b.dataset.a, e.isTrusted);
    ask.classList.remove("answered"); first.classList.remove("answered"); if (e.isTrusted) $("[data-a]").focus({ preventScroll: true });
  });
  addEventListener("keydown", (e) => {
    if (!/^[123]$/.test(e.key) || e.ctrlKey || e.metaKey || e.altKey || ask.classList.contains("answered")) return;
    const r = $(".q").getBoundingClientRect(); if ((!root.classList.contains("stage") || ask.hasAttribute("data-here")) && r.top < innerHeight * .6 && r.bottom > innerHeight * .4) answer(e.key, true);
  });

  // What runs, runs while somebody looks.
  if ("IntersectionObserver" in window) { const eye = new IntersectionObserver((all) => all.forEach((e) => e.target.classList.toggle("alive", e.isIntersecting))); eye.observe($(".scene")); eye.observe($(".under")); }

  // Hold the key: words come out while it is down.
  const key = $(".key"), heard = $(".heard"), words = heard.textContent.split(" "); let t = 0, i = 0;
  heard.replaceChildren(...words.flatMap((w, n) => { const e = document.createElement("i"); e.textContent = w; e.dataset.later = ""; return n ? [" ", e] : [e]; }));
  let shown = false; const sent = $(".sent"), each = [...heard.querySelectorAll("i")], say = () => { if (i < each.length) { delete each[i++].dataset.later; t = setTimeout(say, 190); } };
  let held = false; const down = () => { if (key.dataset.down) return; key.dataset.down = 1; i = 0; each.forEach((e) => (e.dataset.later = "")); t = setTimeout(say, 260); };
  const up = () => { if (!key.dataset.down) return; clearTimeout(t); delete key.dataset.down; if (i === each.length && !shown) { shown = true; sent.dataset.on = ""; setTimeout(() => { delete sent.dataset.on; shown = false; }, 2000); } };
  // Once by itself, when it comes into view, so that you see what it does.
  if (moves.matches && "IntersectionObserver" in window) { const eye = new IntersectionObserver(([e]) => { if (!e.isIntersecting) return; eye.disconnect(); if (!key.dataset.down) { down(); setTimeout(() => held || up(), 1900); } }, { threshold: 1 }); eye.observe(heard); } else each.forEach((e) => delete e.dataset.later);
  key.addEventListener("pointerdown", (e) => { key.setPointerCapture(e.pointerId); held = true; down(); }); for (const n of ["pointerup", "pointercancel", "blur"]) key.addEventListener(n, () => { held = false; up(); });
  const near = () => { const a = document.activeElement, r = key.getBoundingClientRect(); return a === key || ((a === document.body || !a) && r.top > innerHeight * .2 && r.bottom < innerHeight * .8); };
  addEventListener("keydown", (e) => { if (e.key === " " && near()) { e.preventDefault(); if (!e.repeat) { held = true; down(); } } }); addEventListener("keyup", (e) => { if (e.key === " " && key.dataset.down) { held = false; up(); } }); key.addEventListener("contextmenu", (e) => e.preventDefault());

  // Copied: it doesn't need you any more, so nothing stays yellow.
  $("[data-copy]").addEventListener("click", async () => {
    const code = $(".line code"); let ok = false;
    try { await navigator.clipboard.writeText(code.textContent); ok = true; } catch {
      const r = document.createRange(); r.selectNodeContents(code); const s = getSelection(); s.removeAllRanges(); s.addRange(r); try { ok = document.execCommand("copy"); if (ok) s.removeAllRanges(); } catch {}
    }
    $(".last .in > p").textContent = ok ? "Copied. Paste it in the Linux terminal, and it needs you not." : "It’s selected: copy it with Ctrl+C.";
    if (ok) { last.classList.add("answered"); $(".last h2").textContent = "Off you go."; $("[data-copy]").textContent = "Copied"; }
  });
})();
