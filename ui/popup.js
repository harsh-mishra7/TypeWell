const { invoke, Channel } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const statusEl = $("status"), resultEl = $("result"), toastEl = $("toast");
const replaceBtn = $("replace"), copyBtn = $("copy");

let run = 0;          // increases with every capture, so late answers from an old one are ignored
let current = null;   // { id, improved } once a result is ready

function setStatus(text, isError = false) {
  statusEl.textContent = text;
  statusEl.className = isError ? "error" : "muted";
  statusEl.hidden = !text;
}

function reset() {
  current = null;
  resultEl.hidden = true;
  resultEl.textContent = "";
  for (const id of ["fixes", "polish"]) {
    $(id).hidden = true;
    $(id).querySelector("ul").textContent = "";
  }
  replaceBtn.disabled = copyBtn.disabled = true;
  toastEl.hidden = true;
  $("count").textContent = "";
}

// Word-level diff (longest common subsequence). Returns [{ op: "same" | "del" | "ins", text }].
function diffWords(a, b) {
  const x = a.match(/\s+|\S+/g) || [], y = b.match(/\s+|\S+/g) || [];
  const w = y.length + 1;
  const t = new Uint16Array((x.length + 1) * w);
  for (let i = x.length - 1; i >= 0; i--)
    for (let j = y.length - 1; j >= 0; j--)
      t[i * w + j] = x[i] === y[j] ? t[(i + 1) * w + j + 1] + 1 : Math.max(t[(i + 1) * w + j], t[i * w + j + 1]);
  const out = [];
  const push = (op, text) => {
    const last = out[out.length - 1];
    if (last && last.op === op) last.text += text; else out.push({ op, text });
  };
  let i = 0, j = 0;
  while (i < x.length && j < y.length) {
    if (x[i] === y[j]) { push("same", x[i]); i++; j++; }
    else if (t[(i + 1) * w + j] >= t[i * w + j + 1]) push("del", x[i++]);
    else push("ins", y[j++]);
  }
  while (i < x.length) push("del", x[i++]);
  while (j < y.length) push("ins", y[j++]);
  return out;
}

function showDiff(original, improved) {
  resultEl.textContent = "";
  for (const part of diffWords(original, improved)) {
    if (part.op === "same") { resultEl.append(part.text); continue; }
    // Whitespace-only differences are not worth highlighting.
    if (!part.text.trim()) { if (part.op === "ins") resultEl.append(part.text); continue; }
    const el = document.createElement(part.op);
    el.textContent = part.text;
    resultEl.append(el);
  }
}

function showChanges(changes) {
  const fixes = changes.filter((c) => c.type === "fix").length, polish = changes.length - fixes;
  const plural = (n) => `${n} ${n === 1 ? "fix" : "fixes"}`;
  $("count").textContent = [fixes && plural(fixes), polish && `${polish} polish`].filter(Boolean).join(" · ");
  for (const [id, kind] of [["fixes", "fix"], ["polish", "polish"]]) {
    const list = $(id).querySelector("ul");
    for (const c of changes.filter((c) => c.type === kind)) {
      const li = document.createElement("li");
      const span = (cls, text) => {
        const s = document.createElement("span");
        s.className = cls;
        s.textContent = text;
        return s;
      };
      if (c.original) li.append(span("from", c.original), " → ");
      li.append(span("to", c.replacement || "(removed)"), span("tag", c.category.replace(/_/g, " ")));
      if (c.reason) li.append(span("reason", c.reason));
      list.append(li);
    }
    $(id).hidden = !list.children.length;
  }
}

async function start() {
  const capture = await invoke("take_pending");
  if (!capture) return;
  const mine = ++run;
  reset();
  if (capture.error) { setStatus(capture.error, true); return; }

  const original = capture.text;
  setStatus("Improving…");
  const onText = new Channel();
  onText.onmessage = (text) => {
    if (mine !== run) return;
    resultEl.hidden = false;
    resultEl.textContent = text;
  };
  try {
    const done = await invoke("improve", { text: original, onText });
    if (mine !== run) return;
    current = { id: done.id, improved: done.improved };
    resultEl.hidden = false;
    if (done.improved.trim() === original.trim()) {
      resultEl.textContent = done.improved;
      setStatus("Nothing to fix. This message is already good.");
    } else {
      showDiff(original, done.improved);
      setStatus("");
    }
    showChanges(done.changes);
    replaceBtn.disabled = copyBtn.disabled = false;
    replaceBtn.focus();
  } catch (e) {
    if (mine !== run) return;
    resultEl.hidden = true;
    setStatus(String(e), true);
  }
}

async function finish(action) {
  const result = current;
  if (action !== "dismiss" && !result) return;
  run++; // stop showing anything that is still streaming
  try {
    const pasted = await invoke("finish", {
      id: result ? result.id : null,
      action,
      text: action === "dismiss" ? null : result.improved,
    });
    if (action !== "dismiss" && !pasted) {
      toastEl.textContent = action === "replace" ? "Copied. Press Ctrl+V to replace your text." : "Copied.";
      toastEl.hidden = false;
      await new Promise((r) => setTimeout(r, action === "replace" ? 1300 : 600));
    }
  } catch (e) {
    setStatus(String(e), true);
    return;
  }
  await invoke("hide_popup");
  reset();
  setStatus("Select a message in any app, then press your hotkey.");
}

replaceBtn.addEventListener("click", () => finish("replace"));
copyBtn.addEventListener("click", () => finish("copy"));
$("dismiss").addEventListener("click", () => finish("dismiss"));
$("settings").addEventListener("click", () => invoke("open_settings"));
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") finish("dismiss");
  else if (e.key === "Enter" && !replaceBtn.disabled && document.activeElement.tagName !== "BUTTON") finish("replace");
});

listen("capture", start);
start();
