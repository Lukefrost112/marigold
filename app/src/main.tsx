import { Tooltip } from "radix-ui";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App, TitleBar } from "./app";
import { Bar } from "./bar";
import { Notes } from "./notes";
import { GuestApp } from "./guest";
import { isGuest } from "./remote";
import { drawCaret } from "./caret";
import "@fontsource-variable/figtree/wght.css";
import "@fontsource-variable/jetbrains-mono/wght.css";
import "./arabic.css";
import { t } from "./words";
import { Boundary, Button } from "./ui";
import "./styles.css";

const startOver = () => {
  localStorage.removeItem("selected"); // it may be what breaks it
  location.reload();
};
const bar = location.search.includes("bar"), note = location.search.includes("note");
if (note) document.documentElement.dataset.note = "";
const Broken = () => (
  <div className="flex h-full flex-col">
    {!bar && !note && <TitleBar />}
    <div role="alert" className="m-auto p-8 text-center">
      <h1>{t.broken}</h1>
      <p className="mt-1 mb-4 text-dim">{t.brokenText}</p>
      <Button className="main" onClick={startOver}>{t.startOver}</Button>
    </div>
  </div>
);

drawCaret();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Tooltip.Provider delayDuration={400}><Boundary of={0} fallback={<Broken />}>{note ? <Notes /> : bar ? <Bar /> : isGuest() ? <GuestApp /> : <App />}</Boundary></Tooltip.Provider>
  </StrictMode>,
);
