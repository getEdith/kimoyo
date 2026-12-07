const root = document.documentElement;
const search = document.getElementById("q");
const app = document.getElementById("app");
const form = document.querySelector("form.run");
const pickers = new Map();
const THEMES = ["system", "light", "dark"];

function bytes(size) {
  const units = ["B", "KB", "MB", "GB"];
  let value = size;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${size} B` : `${value.toFixed(1)} ${units[unit]}`;
}

function extension(name) {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1, dot + 6) : "file";
}

function typing() {
  return /^(input|textarea|select)$/i.test(document.activeElement.tagName);
}

document.querySelector("[data-theme-toggle]").addEventListener("click", () => {
  const current = root.dataset.theme || "system";
  const next = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
  if (next === "system") {
    delete root.dataset.theme;
    document.cookie = "kimoyo-theme=; path=/; max-age=0; samesite=strict";
  } else {
    root.dataset.theme = next;
    document.cookie = `kimoyo-theme=${next}; path=/; max-age=31536000; samesite=strict`;
  }
});

addEventListener("keydown", (event) => {
  if (event.key === "/" && !typing()) {
    event.preventDefault();
    search.focus();
  }
});

let searchTimer;
let searchToken = 0;
search.addEventListener("input", () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(async () => {
    const query = search.value.trim();
    const token = ++searchToken;
    const url = query ? `/?q=${encodeURIComponent(query)}` : "/";
    const response = await fetch(url, { headers: { "X-Fragment": "1" } });
    if (token !== searchToken || !response.ok) return;
    app.innerHTML = await response.text();
    history.replaceState(null, "", url);
  }, 140);
});

function upload(file, onProgress) {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open("POST", `/api/upload?name=${encodeURIComponent(file.name)}`);
    request.setRequestHeader("X-Kimoyo", "1");
    request.upload.onprogress = (event) => {
      if (event.lengthComputable) onProgress(event.loaded / event.total);
    };
    request.onload = () => {
      let body = {};
      try { body = JSON.parse(request.responseText); } catch { body = {}; }
      if (request.status === 200) resolve(body);
      else reject(new Error(body.error || "Upload failed"));
    };
    request.onerror = () => reject(new Error("Upload failed"));
    request.send(file);
  });
}

function setupPicker(box) {
  const input = box.querySelector("input[type=file]");
  const zone = box.querySelector(".drop");
  const list = box.querySelector(".files");
  const template = document.getElementById("file-row");
  const multiple = input.multiple;
  const items = [];
  const refresh = () => {
    zone.classList.toggle("has", items.length > 0);
    syncOptions();
  };
  const add = (files) => {
    for (const file of Array.from(files)) {
      if (!multiple) for (const old of items.splice(0)) old.row.remove();
      const row = template.content.firstElementChild.cloneNode(true);
      const badge = row.querySelector(".ext");
      const name = row.querySelector(".name");
      const progress = row.querySelector(".progress");
      badge.textContent = extension(file.name);
      name.textContent = file.name;
      name.title = file.name;
      row.querySelector(".size").textContent = bytes(file.size);
      const item = { row };
      row.querySelector(".x").setAttribute("aria-label", `Remove ${file.name}`);
      row.querySelector(".x").addEventListener("click", () => {
        items.splice(items.indexOf(item), 1);
        row.remove();
        refresh();
      });
      const sent = upload(file, (share) => { progress.style.width = `${share * 100}%`; });
      item.path = sent.then((body) => body.path);
      item.path.catch(() => {});
      sent.then((body) => {
        row.classList.add("done");
        if (body.preview) {
          const thumb = document.createElement("img");
          thumb.className = "mini";
          thumb.alt = "";
          thumb.src = body.preview;
          badge.replaceWith(thumb);
        }
        if (body.viewer) {
          name.disabled = false;
          name.dataset.view = body.viewer;
        }
      }, () => row.classList.add("failed"));
      items.push(item);
      list.append(row);
      if (!multiple) break;
    }
    refresh();
  };
  box.addEventListener("click", (event) => {
    if (event.target.closest("[data-pick]")) input.click();
  });
  input.addEventListener("change", () => {
    add(input.files);
    input.value = "";
  });
  const picker = {
    zone,
    add,
    count: () => items.length,
    async value() {
      if (!items.length) return undefined;
      const paths = await Promise.all(items.map((item) => item.path));
      return multiple ? paths : paths[0];
    },
  };
  pickers.set(box, picker);
  return picker;
}

const primaryBox = form && form.querySelector(".picker.primary");
const primary = primaryBox ? setupPicker(primaryBox) : null;
if (form) for (const box of form.querySelectorAll(".picker:not(.primary)")) setupPicker(box);
const mainText = form && form.querySelector("[data-main]");

function syncOptions() {
  if (!form || !primary) return;
  form.querySelector(".options").hidden = primary.count() === 0;
}

if (primary) {
  addEventListener("dragover", (event) => {
    event.preventDefault();
    primary.zone.classList.add("over");
  });
  addEventListener("dragleave", (event) => {
    if (!event.relatedTarget) primary.zone.classList.remove("over");
  });
  addEventListener("drop", (event) => {
    event.preventDefault();
    primary.zone.classList.remove("over");
    if (event.dataTransfer.files.length) primary.add(event.dataTransfer.files);
  });
}

addEventListener("paste", (event) => {
  const files = Array.from(event.clipboardData.files).map((file) => {
    if (!/^image\.\w+$/.test(file.name)) return file;
    const now = new Date();
    const pad = (value) => String(value).padStart(2, "0");
    const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
    return new File([file], `pasted-${stamp}.${file.name.split(".").pop()}`, { type: file.type });
  });
  if (files.length && primary) {
    event.preventDefault();
    primary.add(files);
    return;
  }
  if (!mainText || typing()) return;
  const text = event.clipboardData.getData("text");
  if (!text) return;
  event.preventDefault();
  mainText.value = text;
  mainText.focus();
});

async function collect() {
  const args = {};
  for (const node of form.querySelectorAll("[data-field]")) {
    const name = node.dataset.name;
    const kind = node.dataset.kind;
    const fallback = node.dataset.default || "";
    let value;
    if (kind === "file" || kind === "files") value = await pickers.get(node).value();
    else if (kind === "bool") value = node.checked === (fallback === "true") ? undefined : node.checked;
    else if (kind === "int" || kind === "float") value = node.value === "" ? undefined : Number(node.value);
    else if (kind === "choice") {
      const picked = node.matches("select") ? node.value : (node.querySelector("input:checked") || {}).value;
      value = !picked || picked === fallback ? undefined : picked;
    } else if (kind === "list") {
      const lines = node.value.split("\n").map((line) => line.trim()).filter(Boolean);
      value = lines.length ? lines : undefined;
    } else if (kind === "json") {
      if (node.value.trim()) {
        try { value = JSON.parse(node.value); } catch { throw new Error(`${name} is not valid JSON`); }
      }
    } else value = node.value === "" ? undefined : node.value;
    if (value !== undefined) args[name] = value;
  }
  return args;
}

if (form) {
  const run = form.querySelector("button[type=submit]");
  const error = form.querySelector(".error");
  const result = document.querySelector(".result");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    error.textContent = "";
    result.replaceChildren();
    run.disabled = true;
    run.classList.add("busy");
    try {
      const response = await fetch(`/api/tools/${encodeURIComponent(form.dataset.tool)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Kimoyo": "1", Accept: "text/html" },
        body: JSON.stringify(await collect()),
      });
      if (!response.ok) {
        const body = await response.json().catch(() => ({}));
        throw new Error(body.error || `Request failed (${response.status})`);
      }
      result.innerHTML = await response.text();
      result.scrollIntoView({ behavior: "smooth", block: "start" });
    } catch (failure) {
      error.textContent = failure.message;
    } finally {
      run.disabled = false;
      run.classList.remove("busy");
    }
  });
  addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) form.requestSubmit();
  });
  if (mainText && !primary) mainText.focus();
}

async function openViewer(url) {
  const dialog = document.createElement("dialog");
  dialog.className = "viewer";
  dialog.addEventListener("close", () => dialog.remove());
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog || event.target.closest("[data-close]")) dialog.close();
  });
  document.body.append(dialog);
  dialog.showModal();
  const response = await fetch(url);
  dialog.innerHTML = response.ok ? await response.text() : "<p class=\"empty\">This file is no longer available.</p>";
}

document.addEventListener("click", async (event) => {
  const view = event.target.closest("[data-view]");
  if (view) {
    event.preventDefault();
    openViewer(view.dataset.view);
    return;
  }
  const copy = event.target.closest("[data-copy]");
  if (copy) {
    await navigator.clipboard.writeText(copy.parentElement.querySelector("pre").textContent);
    copy.textContent = "Copied";
    setTimeout(() => { copy.textContent = "Copy"; }, 1400);
    return;
  }
  if (event.target.closest("[data-edit]")) {
    document.querySelector(".result").replaceChildren();
    scrollTo({ top: 0, behavior: "smooth" });
  }
});
