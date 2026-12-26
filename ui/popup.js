const { invoke, Channel } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const statusEl = $("status"), resultEl = $("result"), toastEl = $("toast");
const replaceBtn = $("replace"), copyBtn = $("copy"), moreBtn = $("more");
const variantsEl = $("variants"), variantsStatus = $("variants-status"), variantsList = $("variants-list");

let run = 0;          // increases with every capture, so late answers from an old one are ignored
let current = null;   // { id, original, improved, chosen } once a result is ready. "chosen" is what Replace and Copy use.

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
  variantsEl.hidden = true;
  variantsList.textContent = "";
  resultEl.classList.remove("option", "chosen");
  replaceBtn.disabled = copyBtn.disabled = moreBtn.disabled = true;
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
    current = { id: done.id, original, improved: done.improved, chosen: done.improved };
    resultEl.hidden = false;
    if (done.improved.trim() === original.trim()) {
      resultEl.textContent = done.improved;
      setStatus("Nothing to fix. This message is already good.");
    } else {
      showDiff(original, done.improved);
      setStatus("");
    }
    showChanges(done.changes);
    replaceBtn.disabled = copyBtn.disabled = moreBtn.disabled = false;
    replaceBtn.focus();
  } catch (e) {
    if (mine !== run) return;
    resultEl.hidden = true;
    setStatus(String(e), true);
  }
}

// Marks which text Replace and Copy will use: the improved version or one of the variants.
function choose(text, el) {
  if (!current) return;
  current.chosen = text;
  resultEl.classList.toggle("chosen", el === resultEl);
  for (const b of variantsList.querySelectorAll(".variant")) {
    b.classList.toggle("chosen", b === el);
    b.setAttribute("aria-pressed", b === el);
  }
}

function variantCard(v) {
  const b = document.createElement("button");
  b.className = "variant";
  b.setAttribute("aria-pressed", "false");
  const label = document.createElement("span"), text = document.createElement("span");
  label.className = "label";
  label.textContent = v.label;
  text.className = "text";
  text.textContent = v.text;
  b.append(label, text);
  b.addEventListener("click", () => choose(v.text, b));
  return b;
}

// One type of variant (for example "Formal"): its cards, then a button that adds more of that type.
function variantGroup(first) {
  const group = document.createElement("div"), cards = document.createElement("div");
  const more = document.createElement("button"), note = document.createElement("span");
  group.className = "group";
  cards.className = "cards";
  more.className = "quiet more-type";
  more.textContent = `More ${first.label.toLowerCase()} variants`;
  note.className = "error";
  const texts = [first.text];
  cards.append(variantCard(first));
  more.addEventListener("click", async () => {
    if (!current) return;
    const mine = run;
    more.disabled = true;
    more.textContent = "Writing…";
    note.textContent = "";
    try {
      const list = await invoke("more_variants", { text: current.original, style: first.label, existing: texts });
      if (mine !== run) return;
      for (const v of list) {
        texts.push(v.text);
        cards.append(variantCard(v));
      }
      cards.lastChild.scrollIntoView({ block: "nearest", behavior: "smooth" });
    } catch (e) {
      if (mine !== run) return;
      note.textContent = String(e);
    }
    more.textContent = `More ${first.label.toLowerCase()} variants`;
    more.disabled = false;
  });
  group.append(cards, more, note);
  return group;
}

async function moreVariants() {
  if (!current) return;
  const mine = run;
  moreBtn.disabled = true;
  variantsEl.hidden = false;
  variantsStatus.className = "muted";
  variantsStatus.textContent = "Writing variants…";
  variantsStatus.hidden = false;
  variantsStatus.scrollIntoView({ block: "nearest" });
  try {
    const list = await invoke("variants", { text: current ? current.original : "" });
    if (mine !== run) return;
    choose(current.improved, resultEl);
    variantsList.textContent = "";
    for (const v of list) variantsList.append(variantGroup(v));
    variantsStatus.textContent = "Click a variant to use it, or click the improved version above to go back to it.";
    resultEl.classList.add("option");
    variantsEl.scrollIntoView({ block: "nearest", behavior: "smooth" });
  } catch (e) {
    if (mine !== run) return;
    variantsStatus.textContent = String(e);
    variantsStatus.className = "error";
  }
  if (mine === run) moreBtn.disabled = false;
}

async function finish(action) {
  const result = current;
  if (action !== "dismiss" && !result) return;
  run++; // stop showing anything that is still streaming
  try {
    const pasted = await invoke("finish", {
      id: result ? result.id : null,
      action,
      text: action === "dismiss" ? null : result.chosen,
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
moreBtn.addEventListener("click", moreVariants);
resultEl.addEventListener("click", () => { if (current && resultEl.classList.contains("option")) choose(current.improved, resultEl); });
$("dismiss").addEventListener("click", () => finish("dismiss"));
$("settings").addEventListener("click", () => invoke("open_settings"));
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") finish("dismiss");
  else if (e.key === "Enter" && !replaceBtn.disabled && document.activeElement.tagName !== "BUTTON") finish("replace");
});

listen("capture", start);
start();
