import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const frame = document.getElementById("frame") as HTMLCanvasElement;
const dim = document.getElementById("dim") as HTMLDivElement;
const guideX = document.getElementById("guide-x") as HTMLDivElement;
const guideY = document.getElementById("guide-y") as HTMLDivElement;
const selection = document.getElementById("selection") as HTMLDivElement;
const size = document.getElementById("size") as HTMLDivElement;
const hint = document.getElementById("hint") as HTMLDivElement;

const GAP = 6;
const HINT_OFFSET = 14;
let start: { x: number; y: number } | null = null;
/** Identifies the capture being shown, so a late frame from an old one is ignored. */
let current = -1;

function log(message: string, error = false) {
  void invoke("js_log", { error, message });
}

/** Back to "nothing selected": dim everything, no box. */
function reset() {
  start = null;
  dim.hidden = false;
  selection.hidden = true;
  size.hidden = true;
}

/** Drops the frozen frame so an old capture can never flash up next time. */
function clearFrame() {
  current = -1;
  frame.width = 0;
  frame.height = 0;
  guideX.hidden = true;
  guideY.hidden = true;
  hint.hidden = true;
}

/** Places a tag near (x, y), flipped back inside at the screen edges. */
function place(tag: HTMLElement, x: number, y: number, gap: number) {
  tag.hidden = false;
  let left = x + gap;
  let top = y + gap;
  if (left + tag.offsetWidth > window.innerWidth) left = x - tag.offsetWidth - gap;
  if (top + tag.offsetHeight > window.innerHeight) top = y - tag.offsetHeight - gap;
  tag.style.left = `${left}px`;
  tag.style.top = `${top}px`;
}

/** Before a drag: crosshair lines and a hint follow the pointer. */
function showPointer(x: number, y: number) {
  guideX.hidden = false;
  guideY.hidden = false;
  guideX.style.left = `${x}px`;
  guideY.style.top = `${y}px`;
  place(hint, x, y, HINT_OFFSET);
}

function drawSelection(x: number, y: number) {
  if (!start) return;
  const left = Math.min(start.x, x);
  const top = Math.min(start.y, y);
  const width = Math.abs(x - start.x);
  const height = Math.abs(y - start.y);

  dim.hidden = true;
  guideX.hidden = true;
  guideY.hidden = true;
  hint.hidden = true;
  selection.hidden = false;
  selection.style.left = `${left}px`;
  selection.style.top = `${top}px`;
  selection.style.width = `${width}px`;
  selection.style.height = `${height}px`;

  const ratio = window.devicePixelRatio;
  size.textContent = `${Math.round(width * ratio)} × ${Math.round(height * ratio)}`;
  place(size, left + width, top + height, GAP);
}

function cancel() {
  reset();
  clearFrame();
  void invoke("cancel_capture");
}

window.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  start = { x: e.clientX, y: e.clientY };
  drawSelection(e.clientX, e.clientY);
});

window.addEventListener("pointermove", (e) => {
  if (start) drawSelection(e.clientX, e.clientY);
  else showPointer(e.clientX, e.clientY);
});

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

window.addEventListener("error", (e) => log(e.message, true));
window.addEventListener("unhandledrejection", (e) => log(String(e.reason), true));

// Rust shows this window (dimmed) before sending the event; the frozen frame
// is painted under the dim as soon as its pixels arrive.
void listen<{ nonce: number; width: number; height: number }>("overlay://show", async (event) => {
  const { nonce, width, height } = event.payload;
  const began = performance.now();
  reset();
  current = nonce;

  const pixels = await invoke<ArrayBuffer>("frame_pixels");
  if (current !== nonce) return; // cancelled or superseded while loading
  if (pixels.byteLength !== width * height * 4) {
    log(`frame has ${pixels.byteLength} bytes, expected ${width * height * 4}`, true);
    return;
  }
  frame.width = width;
  frame.height = height;
  frame
    .getContext("2d")!
    .putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
  log(`frame painted ${Math.round(performance.now() - began)} ms after show`);
});

clearFrame();
