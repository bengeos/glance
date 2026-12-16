import { getVersion } from "@tauri-apps/api/app";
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
const providers = [...document.querySelectorAll<HTMLInputElement>('input[name="provider"]')];
const model = $<HTMLSelectElement>("model");
const modelId = $<HTMLElement>("model-id");
const key = $<HTMLInputElement>("key");
const keyState = $<HTMLSpanElement>("key-state");
const testButton = $<HTMLButtonElement>("test");
const keyStatus = $<HTMLParagraphElement>("key-status");
const hotkeyButton = $<HTMLButtonElement>("hotkey");
const hotkeyError = $<HTMLParagraphElement>("hotkey-error");
const health = $<HTMLSpanElement>("health");
const saveStatus = $<HTMLSpanElement>("save-status");

const platform = navigator.platform.toUpperCase();
const isMac = platform.includes("MAC");
const storeName = isMac ? "Keychain" : platform.includes("WIN") ? "Credential Manager" : "system keyring";

let view: SettingsView;
/** The chosen shortcut, in Tauri accelerator syntax (e.g. "Command+Shift+2"). */
let hotkey = "";
let recording = false;

function selected(): ProviderId {
  return (providers.find((p) => p.checked)?.value ?? view.provider) as ProviderId;
}

function setStatus(el: HTMLElement, text: string, tone: "" | "error" | "good" = "") {
  el.textContent = text;
  el.classList.toggle("error", tone === "error");
  el.classList.toggle("good", tone === "good");
}

function setChip(el: HTMLElement, text: string, ok: boolean) {
  el.textContent = text;
  el.classList.toggle("ok", ok);
  el.classList.toggle("warn", !ok);
}

/** The one-glance summary in the header: can Glance capture right now? */
function showHealth() {
  if (view.hotkey_error) setChip(health, "Shortcut conflict", false);
  else if (!view.has_key[view.provider]) setChip(health, "No API key", false);
  else setChip(health, "Ready", true);
}

/** Shows the models and key state for the selected provider. The key itself is never loaded. */
function showProvider() {
  const id = selected();
  model.replaceChildren(
    ...view.available_models[id].map((option) => new Option(option.label, option.id)),
  );
  model.value = view.models[id];
  modelId.textContent = model.value;
  key.value = "";
  key.placeholder = view.has_key[id] ? "•••••••••••• saved" : "Paste your API key";
  setChip(keyState, view.has_key[id] ? `In ${storeName}` : "Not set", view.has_key[id]);
  setStatus(keyStatus, "");
}

/** "Command+Shift+2" → ["⌘", "⇧", "2"] on a Mac, ["Ctrl", "Shift", "2"] elsewhere. */
function keyNames(accelerator: string): string[] {
  const names: Record<string, string> = isMac
    ? { CommandOrControl: "⌘", Command: "⌘", Control: "⌃", Alt: "⌥", Shift: "⇧" }
    : { CommandOrControl: "Ctrl", Control: "Ctrl", Super: "Win" };
  return accelerator.split("+").map((part) => names[part] ?? part);
}

/** Draws keys as keycaps inside the recorder, with an optional trailing note. */
function showKeys(keys: string[], note = "") {
  const nodes: (Node | string)[] = [];
  keys.forEach((name, i) => {
    if (i > 0 && !isMac) {
      const plus = document.createElement("span");
      plus.className = "plus";
      plus.textContent = "+";
      nodes.push(plus);
    }
    const cap = document.createElement("kbd");
    cap.textContent = name;
    nodes.push(cap);
  });
  if (note) nodes.push(note);
  hotkeyButton.replaceChildren(...nodes);
}

async function load() {
  view = await invoke<SettingsView>("get_settings");
  for (const p of providers) p.checked = p.value === view.provider;
  hotkey = view.hotkey;
  showKeys(keyNames(hotkey));
  hotkeyError.hidden = !view.hotkey_error;
  hotkeyError.textContent = `${keyNames(view.hotkey).join(isMac ? " " : " + ")} is in use by another app. Choose a different shortcut.`;
  showProvider();
  showHealth();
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

/** While recording: the modifiers held so far, so the user sees it is listening. */
function showListening(e?: KeyboardEvent) {
  const held = e ? heldModifiers(e) : [];
  if (held.length) showKeys(keyNames(held.join("+")), "…");
  else hotkeyButton.replaceChildren("Press a shortcut…");
}

function startRecording() {
  if (recording) return;
  recording = true;
  hotkeyButton.classList.add("recording");
  showListening();
  // The current shortcut is switched off so pressing it records it instead of capturing.
  void invoke("pause_hotkey");
}

function stopRecording() {
  if (!recording) return;
  recording = false;
  hotkeyButton.classList.remove("recording");
  showKeys(keyNames(hotkey));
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
      showListening(e);
    }
  },
  true,
);

window.addEventListener(
  "keyup",
  (e) => {
    if (recording) showListening(e);
  },
  true,
);

for (const p of providers) p.addEventListener("change", showProvider);

model.addEventListener("change", () => {
  view.models[selected()] = model.value;
  modelId.textContent = model.value;
});

testButton.addEventListener("click", async () => {
  setStatus(keyStatus, "Testing…");
  try {
    await invoke("test_key", { provider: selected(), model: model.value, key: key.value || null });
    setStatus(keyStatus, "Key works", "good");
  } catch (error) {
    setStatus(keyStatus, String(error), "error");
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
    setStatus(saveStatus, "Saved", "good");
  } catch (error) {
    await load();
    setStatus(saveStatus, String(error), "error");
  }
});

$("store-name").textContent = storeName;
void getVersion().then((v) => ($("version").textContent = `v${v}`));
void load();
