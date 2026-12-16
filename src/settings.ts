import { invoke } from "@tauri-apps/api/core";

type ProviderId = "anthropic" | "openai" | "gemini";

interface SettingsView {
  provider: ProviderId;
  models: Record<ProviderId, string>;
  default_models: Record<ProviderId, string>;
  hotkey: string;
  has_key: Record<ProviderId, boolean>;
  hotkey_error: string | null;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const form = $<HTMLFormElement>("form");
const provider = $<HTMLSelectElement>("provider");
const model = $<HTMLInputElement>("model");
const resetModel = $<HTMLButtonElement>("reset-model");
const key = $<HTMLInputElement>("key");
const testButton = $<HTMLButtonElement>("test");
const keyStatus = $<HTMLParagraphElement>("key-status");
const hotkey = $<HTMLInputElement>("hotkey");
const hotkeyError = $<HTMLParagraphElement>("hotkey-error");
const saveStatus = $<HTMLSpanElement>("save-status");

const isMac = navigator.platform.toUpperCase().includes("MAC");
let view: SettingsView;

function selected(): ProviderId {
  return provider.value as ProviderId;
}

function setStatus(el: HTMLElement, text: string, isError = false) {
  el.textContent = text;
  el.classList.toggle("error", isError);
}

/** Shows the model and key state for the selected provider. The key itself is never loaded. */
function showProvider() {
  const id = selected();
  model.value = view.models[id];
  key.value = "";
  key.placeholder = view.has_key[id] ? "Saved" : "Paste your API key";
  setStatus(keyStatus, "");
}

async function load() {
  view = await invoke<SettingsView>("get_settings");
  provider.value = view.provider;
  hotkey.value = view.hotkey;
  hotkeyError.hidden = !view.hotkey_error;
  hotkeyError.textContent = `Shortcut ${view.hotkey} is in use by another app. Choose a different one.`;
  showProvider();
}

/** Turns a key press into Tauri accelerator syntax, e.g. "Command+Shift+2". */
function accelerator(e: KeyboardEvent): string | null {
  let keyName: string;
  if (/^Key[A-Z]$/.test(e.code)) keyName = e.code.slice(3);
  else if (/^Digit[0-9]$/.test(e.code)) keyName = e.code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(e.code)) keyName = e.code;
  else if (e.code === "Space") keyName = "Space";
  else return null;

  const parts: string[] = [];
  if (e.metaKey) parts.push(isMac ? "Command" : "Super");
  if (e.ctrlKey) parts.push("Control");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  // A bare letter or digit would hijack normal typing everywhere.
  if (parts.length === 0 && !keyName.startsWith("F")) return null;
  return [...parts, keyName].join("+");
}

provider.addEventListener("change", showProvider);

model.addEventListener("input", () => {
  view.models[selected()] = model.value;
});

resetModel.addEventListener("click", () => {
  model.value = view.default_models[selected()];
  view.models[selected()] = model.value;
});

hotkey.addEventListener("keydown", (e) => {
  if (e.key === "Tab") return;
  e.preventDefault();
  const combo = accelerator(e);
  if (combo) hotkey.value = combo;
});

testButton.addEventListener("click", async () => {
  setStatus(keyStatus, "Testing…");
  try {
    await invoke("test_key", { provider: selected(), model: model.value, key: key.value || null });
    setStatus(keyStatus, "Key works");
  } catch (error) {
    setStatus(keyStatus, String(error), true);
  }
});

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  setStatus(saveStatus, "");
  try {
    if (key.value.trim()) {
      await invoke("save_key", { provider: selected(), key: key.value });
    }
    await invoke("save_settings", {
      provider: selected(),
      model: model.value,
      hotkey: hotkey.value,
    });
    await load();
    setStatus(saveStatus, "Saved");
  } catch (error) {
    await load();
    setStatus(saveStatus, String(error), true);
  }
});

void load();
