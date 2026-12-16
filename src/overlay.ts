import { invoke } from "@tauri-apps/api/core";

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void invoke("cancel_capture");
});
