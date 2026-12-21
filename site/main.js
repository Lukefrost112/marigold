// Copy buttons, and the window that can be used in the page. Without this script the page still says everything.
for (const box of document.querySelectorAll(".cmd")) {
  const b = box.querySelector(".copy");
  if (!b || !navigator.clipboard) continue;
  b.hidden = false;
  const what = b.textContent;
  let back;
  b.addEventListener("click", async () => {
    try { await navigator.clipboard.writeText(box.querySelector("code").textContent.trim()); b.textContent = "Copied"; }
    catch { getSelection().selectAllChildren(box.querySelector("code")); b.textContent = "Press Ctrl+C"; }
    clearTimeout(back); back = setTimeout(() => (b.textContent = what), 2000);
  });
  b.setAttribute("aria-live", "polite");
}

const stage = document.querySelector("#stage");
if (stage) {
  const go = document.querySelector("#try"), under = document.querySelector("#under"), wide = matchMedia("(min-width: 900px)");
  const fits = () => { if (!go.isConnected) return; go.hidden = !wide.matches; document.querySelector("#nowin").hidden = wide.matches; };
  fits(); wide.addEventListener("change", fits);
  go.addEventListener("click", () => {
    const f = document.createElement("iframe");
    f.title = "Marigold, with made-up sessions"; f.src = "try/?arranged";
    go.textContent = "Opening…"; go.disabled = true;
    // The picture stays until the window behind it is ready, so nothing goes blank or jumps.
    const ready = () => {
      if (!f.contentDocument?.querySelector("nav button")) return void setTimeout(ready, 60);
      stage.classList.add("live"); go.remove(); f.focus({ preventScroll: true });
      under.textContent = "Answer the yellow one, write something, press Ctrl+K. Nothing here is real, and nothing leaves this page.";
    };
    f.addEventListener("load", ready, { once: true });
    stage.append(f);
  });
}
