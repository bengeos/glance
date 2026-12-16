import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

interface PillState {
  kind: "working" | "done" | "error" | "";
  text: string;
  action: string | null;
}

const pill = document.getElementById("pill") as HTMLDivElement;
const text = document.getElementById("text") as HTMLSpanElement;

function render(state: PillState) {
  pill.className = state.kind;
  pill.classList.toggle("clickable", state.action !== null);
  text.textContent = state.text;
}

pill.addEventListener("click", () => void invoke("pill_clicked"));

void listen<PillState>("pill://state", (event) => render(event.payload));
// The first state is sent before this page has loaded, so ask for it too.
void invoke<PillState>("pill_state").then(render);
