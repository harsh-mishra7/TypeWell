// Applies the chosen theme to this window. Loaded in <head>, before the page is drawn.
const THEMES = ["snow", "paper", "bold", "solarized", "newspaper"];

function applyTheme(name) {
  const theme = THEMES.includes(name) ? name : "snow";
  document.documentElement.dataset.theme = theme;
  try { localStorage.setItem("theme", theme); } catch (_) {}
}

// Use the last known theme at once, then check it against the saved settings.
try { applyTheme(localStorage.getItem("theme")); } catch (_) { applyTheme("snow"); }
window.__TAURI__.core.invoke("get_theme").then(applyTheme);
window.__TAURI__.event.listen("theme", (e) => applyTheme(e.payload));
