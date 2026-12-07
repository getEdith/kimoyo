const root = document.documentElement;
const search = document.getElementById("q");
const app = document.getElementById("app");
const form = document.querySelector("form.run");
const pickers = new Map();
const attachments = new Map();
const THEMES = ["system", "light", "dark"];
const NATIVE_IMAGES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif", "image/bmp", "image/svg+xml", "image/x-icon", "image/vnd.microsoft.icon"]);
const TEXT_TYPES = /^(text\/|application\/(json|xml|x-yaml|yaml|toml|javascript|x-subrip|ld\+json))/;
const TEXT_PREVIEW = 512 * 1024;
let results = [];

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

function kindOf(type, name) {
  if (type === "application/pdf") return "pdf";
  if (NATIVE_IMAGES.has(type)) return "image";
  if (type.startsWith("video/")) return "video";
  if (type.startsWith("audio/")) return "audio";
  if (TEXT_TYPES.test(type) || /\.(txt|md|csv|tsv|json|ya?ml|toml|xml|html?|css|js|srt|vtt|log|sql|ini)$/i.test(name)) return "text";
  return null;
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
  const drop = (item) => {
    if (item.url) URL.revokeObjectURL(item.url);
    item.row.remove();
  };
  const add = (files) => {
    for (const file of Array.from(files)) {
      if (!multiple) for (const old of items.splice(0)) drop(old);
      const row = template.content.firstElementChild.cloneNode(true);
      const badge = row.querySelector(".ext");
      const name = row.querySelector(".name");
      const item = { row, file, url: null };
      badge.textContent = extension(file.name);
      name.textContent = file.name;
      name.title = file.name;
      row.querySelector(".size").textContent = bytes(file.size);
      const kind = kindOf(file.type, file.name);
      if (kind) {
        item.url = URL.createObjectURL(file);
        name.disabled = false;
        name.addEventListener("click", () => openViewer({ name: file.name, size: file.size, kind, url: item.url, blob: file }));
        if (kind === "image") {
          const thumb = document.createElement("img");
          thumb.className = "mini";
          thumb.alt = "";
          thumb.src = item.url;
          badge.replaceWith(thumb);
        }
      }
      const remove = row.querySelector(".x");
      remove.setAttribute("aria-label", `Remove ${file.name}`);
      remove.addEventListener("click", () => {
        items.splice(items.indexOf(item), 1);
        drop(item);
        refresh();
      });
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
  const picker = { zone, add, count: () => items.length, files: () => items.map((item) => item.file) };
  pickers.set(box, picker);
  return picker;
}

function setupAttach(box) {
  const input = box.querySelector("input[type=file]");
  const area = box.parentElement.querySelector("textarea");
  const chip = box.querySelector(".attached");
  const pick = box.querySelector("[data-pick]");
  const set = (file) => {
    if (file) attachments.set(box, file);
    else attachments.delete(box);
    area.disabled = Boolean(file);
    chip.hidden = !file;
    pick.hidden = Boolean(file);
    box.querySelector(".attached-name").textContent = file ? `${file.name} (${bytes(file.size)})` : "";
  };
  pick.addEventListener("click", () => input.click());
  input.addEventListener("change", () => {
    set(input.files[0]);
    input.value = "";
  });
  chip.querySelector(".x").addEventListener("click", () => set(null));
  return set;
}

const primaryBox = form && form.querySelector(".picker.primary");
const primary = primaryBox ? setupPicker(primaryBox) : null;
if (form) for (const box of form.querySelectorAll(".picker:not(.primary)")) setupPicker(box);
const attachSetters = new Map();
if (form) for (const box of form.querySelectorAll("[data-attach]")) attachSetters.set(box, setupAttach(box));
const mainText = form && form.querySelector("[data-main]");
const mainAttach = mainText && mainText.parentElement.querySelector("[data-attach]");

function syncOptions() {
  if (!form || !primary) return;
  form.querySelector(".options").hidden = primary.count() === 0;
}

function takeFiles(files) {
  if (primary) {
    primary.add(files);
    return true;
  }
  if (mainAttach) {
    attachSetters.get(mainAttach)(files[0]);
    return true;
  }
  return false;
}

if (form) {
  addEventListener("dragover", (event) => {
    if (!primary && !mainAttach) return;
    event.preventDefault();
    if (primary) primary.zone.classList.add("over");
  });
  addEventListener("dragleave", (event) => {
    if (primary && !event.relatedTarget) primary.zone.classList.remove("over");
  });
  addEventListener("drop", (event) => {
    if (!primary && !mainAttach) return;
    event.preventDefault();
    if (primary) primary.zone.classList.remove("over");
    if (event.dataTransfer.files.length) takeFiles(Array.from(event.dataTransfer.files));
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
  if (files.length && takeFiles(files)) {
    event.preventDefault();
    return;
  }
  if (!mainText || mainText.disabled || typing()) return;
  const text = event.clipboardData.getData("text");
  if (!text) return;
  event.preventDefault();
  mainText.value = text;
  mainText.focus();
});

document.addEventListener("input", (event) => {
  const swatch = event.target.closest("[data-swatch]");
  if (swatch) {
    swatch.parentElement.querySelector("input[type=text]").value = swatch.value;
    return;
  }
  const text = event.target.closest(".color input[type=text]");
  if (text) {
    const value = text.value.trim();
    const short = /^#([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(value);
    const full = short ? `#${short[1]}${short[1]}${short[2]}${short[2]}${short[3]}${short[3]}` : value.slice(0, 7);
    if (/^#[0-9a-f]{6}$/i.test(full)) text.parentElement.querySelector("[data-swatch]").value = full.toLowerCase();
  }
});

function collect() {
  const args = {};
  const files = [];
  for (const node of form.querySelectorAll("[data-field]")) {
    const name = node.dataset.name;
    const kind = node.dataset.kind;
    const fallback = node.dataset.default || "";
    let value;
    if (kind === "file" || kind === "files") {
      for (const file of pickers.get(node).files()) files.push({ field: name, file });
      continue;
    }
    if (kind === "bool") value = node.checked === (fallback === "true") ? undefined : node.checked;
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
    } else if (!node.disabled) value = node.value === "" ? undefined : node.value;
    if (value !== undefined) args[name] = value;
  }
  for (const [box, file] of attachments) files.push({ field: box.dataset.attach, file });
  return { args, files };
}

function bundle({ args, files }) {
  const manifest = new TextEncoder().encode(JSON.stringify({
    args,
    files: files.map(({ field, file }) => ({ field, name: file.name, size: file.size })),
  }));
  const length = new Uint8Array(4);
  new DataView(length.buffer).setUint32(0, manifest.length);
  return new Blob([length, manifest, ...files.map(({ file }) => file)]);
}

function send(tool, body, onProgress) {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open("POST", `/run/${encodeURIComponent(tool)}`);
    request.setRequestHeader("X-Kimoyo", "1");
    request.responseType = "blob";
    request.upload.onprogress = (event) => {
      if (event.lengthComputable) onProgress(event.loaded / event.total);
    };
    request.upload.onload = () => onProgress(1);
    request.onload = async () => {
      if (request.status === 200) {
        resolve(request.response);
        return;
      }
      let message = `Request failed (${request.status})`;
      try { message = JSON.parse(await request.response.text()).error || message; } catch { message = `Request failed (${request.status})`; }
      reject(new Error(message));
    };
    request.onerror = () => reject(new Error("The server could not be reached"));
    request.send(body);
  });
}

async function unpack(blob) {
  const length = new DataView(await blob.slice(0, 4).arrayBuffer()).getUint32(0);
  const head = JSON.parse(await blob.slice(4, 4 + length).text());
  const base = 4 + length;
  const part = (offset, size, type) => blob.slice(base + offset, base + offset + size, type);
  const files = head.files.map((file) => {
    const data = part(file.offset, file.size, file.type);
    const preview = file.preview ? part(file.preview.offset, file.preview.size, file.preview.type) : null;
    return {
      name: file.name,
      size: file.size,
      kind: file.view,
      blob: data,
      url: URL.createObjectURL(data),
      preview: preview ? URL.createObjectURL(preview) : null,
    };
  });
  return { html: head.html, files };
}

function release() {
  for (const file of results) {
    URL.revokeObjectURL(file.url);
    if (file.preview) URL.revokeObjectURL(file.preview);
  }
  results = [];
}

function hydrate(container) {
  const resolve = (ref) => {
    const [what, index] = ref.split(":");
    const file = results[Number(index)];
    return file && (what === "preview" ? file.preview : file.url);
  };
  for (const node of container.querySelectorAll("[data-src]")) node.src = resolve(node.dataset.src) || "";
  for (const node of container.querySelectorAll("[data-href]")) node.href = resolve(node.dataset.href) || "";
}

if (form) {
  const run = form.querySelector("button[type=submit]");
  const label = run.textContent;
  const error = form.querySelector(".error");
  const result = document.querySelector(".result");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    error.textContent = "";
    result.replaceChildren();
    release();
    run.disabled = true;
    run.classList.add("busy");
    try {
      const parts = collect();
      const total = parts.files.reduce((sum, { file }) => sum + file.size, 0);
      const blob = await send(form.dataset.tool, bundle(parts), (share) => {
        run.textContent = share < 1 && total > 4 * 1024 * 1024 ? `Sending ${Math.round(share * 100)}%` : "Working";
      });
      const { html, files } = await unpack(blob);
      results = files;
      result.innerHTML = html;
      hydrate(result);
      result.scrollIntoView({ behavior: "smooth", block: "start" });
    } catch (failure) {
      error.textContent = failure.message;
    } finally {
      run.disabled = false;
      run.classList.remove("busy");
      run.textContent = label;
    }
  });
  addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) form.requestSubmit();
  });
  if (mainText && !primary) mainText.focus();
}

async function openViewer(file) {
  const template = document.getElementById("viewer");
  if (!template) return;
  const dialog = document.createElement("dialog");
  dialog.className = "viewer";
  dialog.append(template.content.cloneNode(true));
  dialog.querySelector("[data-slot=name]").textContent = file.name;
  dialog.querySelector("[data-slot=size]").textContent = bytes(file.size);
  const download = dialog.querySelector("[data-slot=download]");
  download.href = file.url;
  download.download = file.name;
  const body = dialog.querySelector("[data-slot=body]");
  body.classList.add(file.kind);
  dialog.addEventListener("close", () => dialog.remove());
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog || event.target.closest("[data-close]")) dialog.close();
  });
  document.body.append(dialog);
  dialog.showModal();
  let content;
  if (file.kind === "image") content = Object.assign(document.createElement("img"), { src: file.url, alt: file.name });
  else if (file.kind === "rendered") content = Object.assign(document.createElement("img"), { src: file.preview || "", alt: file.name });
  else if (file.kind === "pdf") content = Object.assign(document.createElement("iframe"), { src: file.url, title: file.name });
  else if (file.kind === "video" || file.kind === "audio") content = Object.assign(document.createElement(file.kind), { src: file.url, controls: true });
  else if (file.kind === "text") {
    content = Object.assign(document.createElement("pre"), { className: "viewer-text" });
    const text = await file.blob.slice(0, TEXT_PREVIEW).text();
    content.textContent = file.size > TEXT_PREVIEW ? `${text}\n… showing the first 512 KB of ${bytes(file.size)}` : text;
  } else content = Object.assign(document.createElement("p"), { className: "empty", textContent: "There is no preview for this kind of file." });
  body.append(content);
}

document.addEventListener("click", async (event) => {
  const view = event.target.closest("[data-view]");
  if (view) {
    event.preventDefault();
    const file = results[Number(view.dataset.view)];
    if (file) openViewer(file);
    return;
  }
  const reveal = event.target.closest("[data-reveal]");
  if (reveal) {
    const input = reveal.parentElement.querySelector("input");
    const hidden = input.type === "password";
    input.type = hidden ? "text" : "password";
    reveal.textContent = hidden ? "Hide" : "Show";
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
    release();
    scrollTo({ top: 0, behavior: "smooth" });
  }
});
