const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const keyEl = $("key"), hotkeyEl = $("hotkey"), modelEl = $("model"), messageEl = $("message"), deleteBtn = $("delete");

let hotkey = "";       // GNOME format, for example <Control><Alt>g
let hotkeyLabel = "";  // shown to the user, for example Ctrl+Alt+G
let theme = "snow";

function pickTheme(name) {
  theme = name;
  applyTheme(name); // preview in this window; other windows change on Save
  for (const b of document.querySelectorAll("[data-theme-name]")) b.setAttribute("aria-pressed", b.dataset.themeName === name);
}
for (const b of document.querySelectorAll("[data-theme-name]")) b.addEventListener("click", () => pickTheme(b.dataset.themeName));

function say(text, isError = false) {
  messageEl.textContent = text;
  messageEl.className = isError ? "error" : "muted";
}

async function load() {
  const s = await invoke("get_settings");
  hotkey = s.hotkey;
  hotkeyLabel = s.hotkey_label;
  hotkeyEl.value = hotkeyLabel;
  modelEl.value = s.model;
  $("autostart").checked = s.autostart;
  pickTheme(s.theme);
  keyEl.value = "";
  keyEl.placeholder = s.has_key ? "Saved. Leave empty to keep the current key." : "Paste your key here";
  $("manual").hidden = s.hotkey_supported;
  $("hotkey-hint").hidden = !s.hotkey_supported;
  hotkeyEl.disabled = $("clear-hotkey").disabled = !s.hotkey_supported;
  $("command").textContent = s.trigger_command;
  $("data").textContent = s.saved_messages === 0
    ? "No messages saved yet. TypeWell saves only the messages you check with the hotkey, on this computer."
    : `${s.saved_messages} checked message${s.saved_messages === 1 ? "" : "s"} saved on this computer.`;
  deleteBtn.disabled = s.saved_messages === 0;
  deleteBtn.textContent = "Delete all saved messages";
  delete deleteBtn.dataset.armed;
}

hotkeyEl.addEventListener("keydown", (e) => {
  if (e.key === "Tab") return;
  e.preventDefault();
  if (["Control", "Alt", "Shift", "Meta", "Super", "OS"].includes(e.key)) return;
  let name, label;
  if (/^Key[A-Z]$/.test(e.code)) { label = e.code[3]; name = label.toLowerCase(); }
  else if (/^Digit[0-9]$/.test(e.code)) { name = label = e.code[5]; }
  else if (/^F([1-9]|1[0-2])$/.test(e.code)) { name = label = e.code; }
  else if (e.code === "Space") { name = "space"; label = "Space"; }
  else { say("Use a letter, a number, Space or a function key.", true); return; }
  if (!e.ctrlKey && !e.altKey && !e.metaKey && !/^F/.test(name)) {
    say("Add Ctrl, Alt or Super to the hotkey.", true);
    return;
  }
  const mods = [[e.ctrlKey, "<Control>", "Ctrl"], [e.altKey, "<Alt>", "Alt"], [e.shiftKey, "<Shift>", "Shift"], [e.metaKey, "<Super>", "Super"]]
    .filter(([on]) => on);
  hotkey = mods.map((m) => m[1]).join("") + name;
  hotkeyLabel = [...mods.map((m) => m[2]), label].join("+");
  hotkeyEl.value = hotkeyLabel;
  say("");
});

$("clear-hotkey").addEventListener("click", () => {
  hotkey = hotkeyLabel = hotkeyEl.value = "";
});

$("save").addEventListener("click", async () => {
  try {
    await invoke("save_settings", { hotkey, hotkeyLabel, model: modelEl.value, autostart: $("autostart").checked, theme, apiKey: keyEl.value || null });
    await load();
    say(hotkeyLabel ? `Saved. Select text in any app and press ${hotkeyLabel}.` : "Saved.");
  } catch (e) {
    say(String(e), true);
  }
});

deleteBtn.addEventListener("click", async () => {
  if (!deleteBtn.dataset.armed) {
    deleteBtn.dataset.armed = "1";
    deleteBtn.textContent = "Click again to delete everything";
    return;
  }
  try {
    await invoke("delete_all_data");
    await load();
    say("All saved messages were deleted.");
  } catch (e) {
    say(String(e), true);
  }
});

listen("refresh", load);
load();
