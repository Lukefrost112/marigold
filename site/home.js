(() => {
  const $ = (q, r = document) => r.querySelector(q), moves = matchMedia("(prefers-reduced-motion: no-preference)");
  const flower = $(".flower"), first = $(".first"), ask = $(".ask"), last = $(".last");

  // The rhyme is said once, when the page opens at the top.
  if (moves.matches && scrollY < 200) {
    flower.classList.add("counting");
    (document.fonts ? document.fonts.ready : Promise.resolve()).then(() => setTimeout(() => {
      flower.classList.add("said"); flower.classList.remove("counting");
      setTimeout(() => flower.classList.remove("said"), 2600);
    }, 350));
  }

  // Scrolling plucks the green petals, one after another, in step with the scroll; back up and they return.
  // The first screen is held (.pin) for as long as that takes, so the flower stays in view.
  const pin = $(".pin"), loose = [...flower.querySelectorAll(".p:not(.you)")];
  if (moves.matches && pin && loose.length) {
    document.documentElement.classList.add("scrolly");
    const away = loose.map((p) => {
      const turn = parseFloat(p.parentNode.getAttribute("transform").slice(7)) * Math.PI / 180;
      return { p, x: 1300 * Math.sin(turn), y: 1300 * Math.cos(turn) };
    });
    // The darker ring behind the petals draws in as they go, keeping its own turn (its transform attribute).
    const ring = [...flower.querySelectorAll(".k")].map((k) => ({ k, turn: parseFloat(k.getAttribute("transform").slice(7)) }));
    let asked = false;
    const draw = () => {
      asked = false;
      const room = pin.offsetHeight - first.offsetHeight, done = Math.min(1, Math.max(0, (scrollY - pin.offsetTop) / (room * 0.85)));
      away.forEach(({ p, x, y }, k) => {
        if (p.dataset.off) return;
        const t = Math.min(1, Math.max(0, done * (away.length + 1) - k - 0.5)), e = t * t;
        p.style.transform = t ? `translate(${x * e + 40 * Math.sin(Math.PI * t)}px, ${y * e}px) rotate(${70 * e}deg)` : "";
        p.style.opacity = t > 0.75 ? String(1 - (t - 0.75) / 0.25) : "";
      });
      ring.forEach(({ k, turn }) => {
        k.style.transform = done ? `rotate(${turn}deg) scale(${1 - 0.7 * done})` : "";
        k.style.opacity = done > 0.6 ? String(1 - (done - 0.6) / 0.4) : "";
      });
    };
    addEventListener("scroll", () => { if (!asked) { asked = true; requestAnimationFrame(draw); } }, { passive: true });
    addEventListener("resize", draw); draw();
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
  const answer = (n) => { ask.classList.add("answered"); first.classList.add("answered"); $(".done p").textContent = says[n]; $(".done h2").focus({ preventScroll: true }); };
  ask.addEventListener("click", (e) => {
    const b = e.target.closest("button"); if (!b) return;
    if (b.dataset.a) return answer(b.dataset.a);
    ask.classList.remove("answered"); first.classList.remove("answered"); $("[data-a]").focus({ preventScroll: true });
  });
  addEventListener("keydown", (e) => {
    if (!/^[123]$/.test(e.key) || e.ctrlKey || e.metaKey || e.altKey || ask.classList.contains("answered")) return;
    const r = $(".q").getBoundingClientRect(); if (r.top < innerHeight * .6 && r.bottom > innerHeight * .4) answer(e.key);
  });

  // What runs, runs while somebody looks.
  if ("IntersectionObserver" in window) new IntersectionObserver(([e]) => $(".scene").classList.toggle("alive", e.isIntersecting), { threshold: .25 }).observe($(".run"));

  // Hold the key: words come out while it is down.
  const key = $(".key"), heard = $(".heard"), said = "Fix that one too and run everything."; let t = 0;
  const down = () => { if (key.dataset.down) return; key.dataset.down = 1; heard.textContent = ""; let i = 0; const w = said.split(" "); const next = () => { heard.textContent = w.slice(0, ++i).join(" "); if (i < w.length) t = setTimeout(next, 190); }; t = setTimeout(next, 260); };
  const up = () => { if (!key.dataset.down) return; clearTimeout(t); delete key.dataset.down; if (!heard.textContent) heard.textContent = "Hold it a little longer."; };
  key.addEventListener("pointerdown", (e) => { key.setPointerCapture(e.pointerId); down(); }); for (const n of ["pointerup", "pointercancel", "blur"]) key.addEventListener(n, up);
  const near = () => { const a = document.activeElement, r = key.getBoundingClientRect(); return (a === key || a === document.body || !a) && r.bottom > 0 && r.top < innerHeight; };
  addEventListener("keydown", (e) => { if (e.key === " " && near()) { e.preventDefault(); if (!e.repeat) down(); } }); addEventListener("keyup", (e) => { if (e.key === " " && key.dataset.down) up(); }); key.addEventListener("contextmenu", (e) => e.preventDefault());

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
