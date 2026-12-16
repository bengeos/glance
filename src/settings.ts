import { invoke } from "@tauri-apps/api/core";

type ProviderId = "anthropic" | "openai" | "gemini";

interface ModelOption {
  id: string;
  label: string;
}

interface SettingsView {
  provider: ProviderId;
  models: Record<ProviderId, string>;
  available_models: Record<ProviderId, ModelOption[]>;
  hotkey: string;
  has_key: Record<ProviderId, boolean>;
  hotkey_error: string | null;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const form = $<HTMLFormElement>("form");
const provider = $<HTMLSelectElement>("provider");
const model = $<HTMLSelectElement>("model");
const key = $<HTMLInputElement>("key");
const testButton = $<HTMLButtonElement>("test");
const keyStatus = $<HTMLParagraphElement>("key-status");
const hotkeyButton = $<HTMLButtonElement>("hotkey");
const hotkeyError = $<HTMLParagraphElement>("hotkey-error");
const saveStatus = $<HTMLSpanElement>("save-status");

const isMac = navigator.platform.toUpperCase().includes("MAC");
let view: SettingsView;
/** The chosen shortcut, in Tauri accelerator syntax (e.g. "Command+Shift+2"). */
let hotkey = "";
let recording = false;

function selected(): ProviderId {
  return provider.value as ProviderId;
}

function setStatus(el: HTMLElement, text: string, isError = false) {
  el.textContent = text;
  el.classList.toggle("error", isError);
}

/** Shows the models and key state for the selected provider. The key itself is never loaded. */
function showProvider() {
  const id = selected();
  model.replaceChildren(
    ...view.available_models[id].map((option) => new Option(option.label, option.id)),
  );
  model.value = view.models[id];
  key.value = "";
  key.placeholder = view.has_key[id] ? "Saved" : "Paste your API key";
  setStatus(keyStatus, "");
}

/** "Command+Shift+2" → "⌘ ⇧ 2" on a Mac, "Ctrl + Shift + 2" elsewhere. */
function pretty(accelerator: string): string {
  const names: Record<string, string> = isMac
    ? { CommandOrControl: "⌘", Command: "⌘", Control: "⌃", Alt: "⌥", Shift: "⇧" }
    : { CommandOrControl: "Ctrl", Control: "Ctrl", Super: "Win" };
  const parts = accelerator.split("+").map((part) => names[part] ?? part);
  return parts.join(isMac ? " " : " + ");
}

function showHotkey() {
  hotkeyButton.textContent = pretty(hotkey);
}

async function load() {
  view = await invoke<SettingsView>("get_settings");
  provider.value = view.provider;
  hotkey = view.hotkey;
  showHotkey();
  hotkeyError.hidden = !view.hotkey_error;
  hotkeyError.textContent = `Shortcut ${pretty(view.hotkey)} is in use by another app. Choose a different one.`;
  showProvider();
}

function heldModifiers(e: KeyboardEvent): string[] {
  const parts: string[] = [];
  if (e.metaKey) parts.push(isMac ? "Command" : "Super");
  if (e.ctrlKey) parts.push("Control");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  return parts;
}

/** Turns a key press into Tauri accelerator syntax, or null if it is not a usable shortcut yet. */
function accelerator(e: KeyboardEvent): string | null {
  let keyName: string;
  if (/^Key[A-Z]$/.test(e.code)) keyName = e.code.slice(3);
  else if (/^Digit[0-9]$/.test(e.code)) keyName = e.code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(e.code)) keyName = e.code;
  else if (e.code === "Space") keyName = "Space";
  else return null;

  const modifiers = heldModifiers(e);
  // A bare letter or digit would hijack normal typing everywhere.
  if (modifiers.length === 0 && !keyName.startsWith("F")) return null;
  return [...modifiers, keyName].join("+");
}

function startRecording() {
  if (recording) return;
  recording = true;
  hotkeyButton.classList.add("recording");
  hotkeyButton.textContent = "Press a shortcut…";
  // The current shortcut is switched off so pressing it records it instead of capturing.
  void invoke("pause_hotkey");
}

function stopRecording() {
  if (!recording) return;
  recording = false;
  hotkeyButton.classList.remove("recording");
  showHotkey();
  void invoke("resume_hotkey");
}

hotkeyButton.addEventListener("click", startRecording);
hotkeyButton.addEventListener("blur", stopRecording);

window.addEventListener(
  "keydown",
  (e) => {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      stopRecording();
      return;
    }
    const combo = accelerator(e);
    if (combo) {
      hotkey = combo;
      stopRecording();
    } else {
      // Show the modifiers held so far, so the user sees it is listening.
      const held = heldModifiers(e);
      hotkeyButton.textContent = held.length ? `${pretty(held.join("+"))} …` : "Press a shortcut…";
    }
  },
  true,
);

window.addEventListener(
  "keyup",
  (e) => {
    if (!recording) return;
    const held = heldModifiers(e);
    hotkeyButton.textContent = held.length ? `${pretty(held.join("+"))} …` : "Press a shortcut…";
  },
  true,
);

provider.addEventListener("change", showProvider);

model.addEventListener("change", () => {
  view.models[selected()] = model.value;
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
    await invoke("save_settings", { provider: selected(), model: model.value, hotkey });
    await load();
    setStatus(saveStatus, "Saved");
  } catch (error) {
    await load();
    setStatus(saveStatus, String(error), true);
  }
});

void load();
