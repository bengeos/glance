import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const frame = document.getElementById("frame") as HTMLImageElement;
const dim = document.getElementById("dim") as HTMLDivElement;
const selection = document.getElementById("selection") as HTMLDivElement;
const size = document.getElementById("size") as HTMLDivElement;

const LABEL_GAP = 6;
let start: { x: number; y: number } | null = null;

function reset() {
  start = null;
  dim.hidden = false;
  selection.hidden = true;
  size.hidden = true;
}

function draw(x: number, y: number) {
  if (!start) return;
  const left = Math.min(start.x, x);
  const top = Math.min(start.y, y);
  const width = Math.abs(x - start.x);
  const height = Math.abs(y - start.y);

  dim.hidden = true;
  selection.hidden = false;
  selection.style.left = `${left}px`;
  selection.style.top = `${top}px`;
  selection.style.width = `${width}px`;
  selection.style.height = `${height}px`;

  const ratio = window.devicePixelRatio;
  size.textContent = `${Math.round(width * ratio)} × ${Math.round(height * ratio)}`;
  size.hidden = false;
  // Just outside the bottom-right corner, flipped inside at the screen edge.
  let labelLeft = left + width + LABEL_GAP;
  let labelTop = top + height + LABEL_GAP;
  if (labelLeft + size.offsetWidth > window.innerWidth) {
    labelLeft = left + width - size.offsetWidth - LABEL_GAP;
  }
  if (labelTop + size.offsetHeight > window.innerHeight) {
    labelTop = top + height - size.offsetHeight - LABEL_GAP;
  }
  size.style.left = `${labelLeft}px`;
  size.style.top = `${labelTop}px`;
}

function cancel() {
  reset();
  clearFrame();
  void invoke("cancel_capture");
}

window.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  start = { x: e.clientX, y: e.clientY };
  draw(e.clientX, e.clientY);
});

window.addEventListener("pointermove", (e) => draw(e.clientX, e.clientY));

window.addEventListener("pointerup", (e) => {
  if (e.button !== 0 || !start) return;
  const selected = { x0: start.x, y0: start.y, x1: e.clientX, y1: e.clientY };
  reset();
  clearFrame();
  void invoke("finish_selection", {
    selection: selected,
    logicalWidth: window.innerWidth,
    logicalHeight: window.innerHeight,
  });
});

window.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  cancel();
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") cancel();
});

/** Drops the frozen frame so an old capture can never flash up next time. */
function clearFrame() {
  frame.hidden = true;
  frame.removeAttribute("src");
}

frame.addEventListener("load", () => {
  frame.hidden = false;
});
frame.addEventListener("error", () => {
  if (frame.getAttribute("src")) void invoke("log_error", { message: "frame failed to load" });
});
window.addEventListener("error", (e) => void invoke("log_error", { message: e.message }));
window.addEventListener("unhandledrejection", (e) =>
  void invoke("log_error", { message: String(e.reason) }),
);

// Rust shows this window right after sending the event; the dim is visible
// at once and the frozen frame appears as soon as it has loaded.
void listen<{ nonce: number }>("overlay://show", (event) => {
  reset();
  frame.hidden = true;
  frame.src = `${convertFileSrc("frame", "glance")}?n=${event.payload.nonce}`;
});

clearFrame();
