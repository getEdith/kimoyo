const root = document.documentElement;
const search = document.getElementById("q");
const main = document.getElementById("app");
const form = document.querySelector("form.app");
const workspace = form ? form.dataset.workspace : "";
const pickers = new Map();
const attachments = new Map();
const editors = new Map();
const THEMES = ["system", "light", "dark"];
const NATIVE_IMAGES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif", "image/bmp", "image/svg+xml", "image/x-icon", "image/vnd.microsoft.icon"]);
const TEXT_TYPES = /^(text\/|application\/(json|xml|x-yaml|yaml|toml|javascript|x-subrip|ld\+json))/;
const TEXT_PREVIEW = 512 * 1024;
const TEXT_COPY_MAX = 8 * 1024 * 1024;
const SVG = "http://www.w3.org/2000/svg";
const RESTORE_MAX = 256 * 1024 * 1024;
const stored = new WeakMap();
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
  const active = document.activeElement;
  return Boolean(active) && (/^(input|textarea|select)$/i.test(active.tagName) || active.isContentEditable);
}

function round(value) {
  return Math.round(value * 10) / 10;
}

const WAVEFORM_BYTES = 256 * 1024 * 1024;

function clock(seconds) {
  if (!Number.isFinite(seconds)) return "0:00.0";
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds - hours * 3600 - minutes * 60;
  const tail = `${rest < 10 ? "0" : ""}${rest.toFixed(1)}`;
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${tail}` : `${minutes}:${tail}`;
}

function kindOf(type, name) {
  if (type === "application/pdf" || /\.pdf$/i.test(name)) return "pdf";
  if (NATIVE_IMAGES.has(type)) return "image";
  if (type.startsWith("video/")) return "video";
  if (type.startsWith("audio/")) return "audio";
  if (TEXT_TYPES.test(type) || /\.(txt|md|csv|tsv|json|ya?ml|toml|xml|html?|css|js|srt|vtt|log|sql|ini)$/i.test(name)) return "text";
  return null;
}

function make(tag, props = {}, ...kids) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...kids.filter((kid) => kid != null));
  return node;
}

function svgNode(tag, attrs = {}) {
  const node = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attrs)) if (value != null) node.setAttribute(key, value);
  return node;
}

function framedHead(blob) {
  return blob.slice(0, 4).arrayBuffer().then(async (buffer) => {
    const length = new DataView(buffer).getUint32(0);
    return { head: JSON.parse(await blob.slice(4, 4 + length).text()), base: 4 + length };
  });
}

function send(method, url, body, onProgress) {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open(method, url);
    request.setRequestHeader("X-Kimoyo", "1");
    request.responseType = "blob";
    if (onProgress) {
      request.upload.onprogress = (event) => {
        if (event.lengthComputable) onProgress(event.loaded / event.total);
      };
      request.upload.onload = () => onProgress(1);
    }
    request.onload = async () => {
      if (request.status === 200) {
        resolve(request.response);
        return;
      }
      const failure = new Error(`Request failed (${request.status})`);
      failure.status = request.status;
      try {
        const reply = JSON.parse(await request.response.text());
        if (reply.error) failure.message = reply.error;
        failure.kind = reply.kind;
      } catch {
        failure.kind = undefined;
      }
      reject(failure);
    };
    request.onerror = () => reject(new Error("The server could not be reached"));
    request.send(body);
  });
}

function post(url, body, onProgress) {
  return send("POST", url, body, onProgress);
}

function units(seconds, smallest) {
  const parts = [[Math.floor(seconds / 86400), "d"], [Math.floor(seconds / 3600) % 24, "h"], [Math.floor(seconds / 60) % 60, "m"], [seconds % 60, "s"]];
  const last = smallest === "m" ? 3 : 4;
  const first = Math.min(Math.max(parts.findIndex(([count]) => count > 0), 0), last - 1);
  return parts.slice(first, last).map(([count, unit]) => `${count}${unit}`).join(" ");
}

function span(ms) {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 10000) return `${(ms / 1000).toFixed(1)}s`;
  return units(Math.round(ms / 1000), "s");
}

function remaining(ms) {
  if (ms < 60000) return "under a minute left";
  return `about ${units(Math.round(ms / 60000) * 60, "m")} left`;
}

function bundle(manifest, files) {
  const head = new TextEncoder().encode(JSON.stringify({
    ...manifest,
    files: files.map(({ field, file }) => {
      const ref = stored.get(file);
      const entry = { field, name: file.name, size: file.size };
      return ref ? { ...entry, from: { job: ref.job, input: ref.input } } : entry;
    }),
  }));
  const length = new Uint8Array(4);
  new DataView(length.buffer).setUint32(0, head.length);
  return new Blob([length, head, ...files.filter(({ file }) => !stored.has(file)).map(({ file }) => file)]);
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function blobOf(file) {
  if (file instanceof Blob) return file;
  if (file.blob) return file.blob;
  const response = await fetch(file.url, { cache: "no-store" });
  if (!response.ok) throw new Error(`Could not read ${file.name}`);
  return response.blob();
}

async function textOf(file, limit) {
  if (file instanceof Blob || file.blob) return (file.blob || file).slice(0, limit).text();
  const response = await fetch(file.url, { cache: "no-store", headers: { Range: `bytes=0-${limit - 1}` } });
  if (!response.ok) throw new Error(`Could not read ${file.name}`);
  return response.text();
}

function pagesOf(file, limit) {
  const params = new URLSearchParams();
  if (limit) params.set("limit", String(limit));
  const ref = file instanceof Blob ? stored.get(file) : file;
  if (ref && ref.job) {
    params.set("job", ref.job);
    if (ref.input != null) params.set("input", String(ref.input));
    else params.set("output", String(ref.index));
    return post(`/pages?${params}`, null);
  }
  return post(`/pages?${params}`, file instanceof Blob ? file : file.blob);
}

async function getJob(id) {
  const response = await fetch(`/api/jobs/${encodeURIComponent(id)}`, { cache: "no-store" });
  const reply = await response.json().catch(() => ({}));
  if (!response.ok) {
    const failure = new Error(reply.error || "This job no longer exists");
    failure.status = response.status;
    throw failure;
  }
  return reply;
}

function jobAction(id, action, body) {
  return send("POST", `/api/jobs/${encodeURIComponent(id)}/${action}`, JSON.stringify(body || {})).then((blob) => blob.text()).then((text) => JSON.parse(text || "{}"));
}

function fromJob(info) {
  return {
    html: info.html || "",
    files: info.outputs.map((output) => ({
      name: output.name,
      size: output.size,
      type: output.type,
      kind: output.view,
      url: output.url,
      preview: output.preview,
      job: info.id,
      index: output.index,
    })),
  };
}

const runningBadge = document.querySelector("[data-running-badge]");
function setRunning(count) {
  if (!runningBadge) return;
  runningBadge.textContent = String(count);
  runningBadge.hidden = !count;
}

async function refreshRunning() {
  if (document.hidden) return;
  const reply = await fetch("/api/health", { cache: "no-store" }).then((response) => response.json()).catch(() => null);
  if (reply && typeof reply.running === "number") setRunning(reply.running);
}
setInterval(refreshRunning, 5000);
document.addEventListener("visibilitychange", refreshRunning);

const drawer = matchMedia("(max-width: 1100px)");
const openNav = (focusSearch) => {
  document.body.classList.add("nav-open");
  if (focusSearch) setTimeout(() => search.focus(), 160);
};
const closeNav = () => document.body.classList.remove("nav-open");
document.querySelector("[data-nav-open]").addEventListener("click", () => openNav(false));
document.querySelector("[data-nav-search]").addEventListener("click", () => openNav(true));
document.querySelector("[data-nav-close]").addEventListener("click", closeNav);
addEventListener("keydown", (event) => {
  if (event.key === "Escape" && document.body.classList.contains("nav-open")) closeNav();
});
drawer.addEventListener("change", closeNav);

for (const toggle of document.querySelectorAll("[data-theme-toggle]")) toggle.addEventListener("click", () => {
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

function remember(key, value) {
  try {
    if (value === undefined) return localStorage.getItem(key);
    localStorage.setItem(key, value);
  } catch {
    return null;
  }
  return null;
}

if (remember("kimoyo-nav") === "collapsed") document.body.classList.add("nav-collapsed");
document.querySelector("[data-nav-toggle]").addEventListener("click", () => {
  if (drawer.matches) {
    closeNav();
    return;
  }
  const collapsed = document.body.classList.toggle("nav-collapsed");
  remember("kimoyo-nav", collapsed ? "collapsed" : "open");
});
const currentLink = document.querySelector(".cat li a[aria-current]");
if (currentLink) {
  const list = currentLink.closest(".cats");
  list.scrollTop = currentLink.offsetTop - list.offsetTop - list.clientHeight / 2;
}

addEventListener("keydown", (event) => {
  if (event.key === "/" && !typing()) {
    event.preventDefault();
    if (drawer.matches) openNav(true);
    else {
      document.body.classList.remove("nav-collapsed");
      search.focus();
    }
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
    main.innerHTML = await response.text();
    document.body.classList.remove("page-tool", "page-api");
    document.body.classList.add("page-home");
    history.replaceState(null, "", url);
  }, 140);
});

const errorBar = form && form.querySelector("[data-error]");
const statusLeft = form && form.querySelector("[data-status-left]");
const statusRight = form && form.querySelector("[data-status-right]");

function showError(message) {
  if (!errorBar) return;
  errorBar.textContent = message || "";
  errorBar.hidden = !message;
}

function status(left, right) {
  if (left != null && statusLeft) statusLeft.innerHTML = left;
  if (right != null && statusRight) statusRight.textContent = right;
}

function announceFiles(name) {
  document.dispatchEvent(new CustomEvent("files-changed", { detail: { name } }));
}

function sortable(list, itemSelector, onDrop) {
  let dragged = null;
  list.addEventListener("dragstart", (event) => {
    dragged = event.target.closest(itemSelector);
    if (!dragged) return;
    dragged.classList.add("dragging");
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", "");
  });
  list.addEventListener("dragover", (event) => {
    if (!dragged) return;
    event.preventDefault();
    event.stopPropagation();
    const over = event.target.closest(itemSelector);
    for (const item of list.querySelectorAll(".drop-before")) item.classList.remove("drop-before");
    if (over && over !== dragged) over.classList.add("drop-before");
  });
  list.addEventListener("drop", (event) => {
    if (!dragged) return;
    event.preventDefault();
    event.stopPropagation();
    const over = event.target.closest(itemSelector);
    if (over && over !== dragged) over.before(dragged);
    else if (!over) list.append(dragged);
  });
  list.addEventListener("dragend", () => {
    if (!dragged) return;
    dragged.classList.remove("dragging");
    for (const item of list.querySelectorAll(".drop-before")) item.classList.remove("drop-before");
    dragged = null;
    onDrop();
  });
}

function setupPicker(box) {
  const input = box.querySelector("input[type=file]");
  const zone = box.querySelector(".drop");
  const list = box.querySelector(".files");
  const template = document.getElementById("file-row");
  const multiple = input.multiple;
  let items = [];
  const refresh = () => {
    zone.classList.toggle("has", items.length > 0);
    announceFiles(box.dataset.name);
  };
  const drop = (item) => {
    if (item.url && item.url.startsWith("blob:")) URL.revokeObjectURL(item.url);
    item.row.remove();
  };
  const add = (files) => {
    for (const file of Array.from(files)) {
      if (!multiple) for (const old of items.splice(0)) drop(old);
      const row = template.content.firstElementChild.cloneNode(true);
      const badge = row.querySelector(".ext");
      const name = row.querySelector(".name");
      const ref = stored.get(file);
      const item = { row, file, url: ref && ref.placeholder ? ref.url : URL.createObjectURL(file), kind: kindOf(file.type, file.name) };
      row._item = item;
      if (!multiple) row.draggable = false;
      badge.textContent = extension(file.name);
      name.textContent = file.name;
      name.title = file.name;
      row.querySelector(".size").textContent = bytes(file.size);
      if (item.kind) {
        name.disabled = false;
        name.addEventListener("click", () => openViewer({ name: file.name, size: file.size, kind: item.kind === "pdf" ? "pdf" : item.kind, url: item.url, blob: ref && ref.placeholder ? null : file }));
        if (item.kind === "image") badge.replaceWith(make("img", { className: "mini", alt: "", src: item.url }));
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
  if (multiple) {
    sortable(list, "li", () => {
      items = [...list.children].map((row) => row._item);
      refresh();
    });
  }
  box.addEventListener("click", (event) => {
    if (event.target.closest("[data-pick]")) input.click();
  });
  input.addEventListener("change", () => {
    add(input.files);
    input.value = "";
  });
  const picker = {
    box,
    zone,
    add,
    input,
    multiple,
    count: () => items.length,
    files: () => items.map((item) => item.file),
    items: () => items,
    reorder(order) {
      items = order.map((index) => items[index]);
      list.replaceChildren(...items.map((item) => item.row));
      refresh();
    },
  };
  pickers.set(box, picker);
  return picker;
}

function pickerNamed(name) {
  for (const [box, picker] of pickers) if (box.dataset.name === name) return picker;
  return null;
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
    area.dispatchEvent(new Event("input", { bubbles: true }));
  };
  pick.addEventListener("click", () => input.click());
  input.addEventListener("change", () => {
    set(input.files[0]);
    input.value = "";
  });
  chip.querySelector(".x").addEventListener("click", () => set(null));
  return set;
}

function readSub(node, problems) {
  const type = node.dataset.type;
  if (type === "bool") return node.checked ? true : undefined;
  if (type === "file") return node._file ? "" : undefined;
  const raw = (node.value || "").trim();
  if (raw === "") return undefined;
  if (type === "number") {
    const number = Number(raw);
    if (Number.isNaN(number)) problems.push(`${raw} is not a number`);
    return number;
  }
  if (type === "page") return /^\d+$/.test(raw) ? Number(raw) : raw;
  return node.tagName === "TEXTAREA" ? node.value : raw;
}

function setupSubFiles(scope) {
  for (const holder of scope.querySelectorAll("[data-type=file]")) {
    if (holder._ready) continue;
    holder._ready = true;
    const input = holder.querySelector("input[type=file]");
    holder.querySelector("[data-sub-pick]").addEventListener("click", () => input.click());
    input.addEventListener("change", () => {
      holder._file = input.files[0] || null;
      holder.querySelector(".sub-file-name").textContent = holder._file ? holder._file.name : "";
      input.value = "";
      holder.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }
}

function setupRecord(box) {
  return {
    collect() {
      const object = {};
      const problems = [];
      for (const node of box.querySelectorAll("[data-sub]")) {
        const value = readSub(node, problems);
        if (value !== undefined) object[node.dataset.sub] = value;
      }
      if (problems.length) throw new Error(problems[0]);
      return { value: Object.keys(object).length ? object : undefined, files: [] };
    },
  };
}

function setupPairs(box) {
  const list = box.querySelector(".rows");
  const template = box.querySelector("template");
  const add = () => {
    const row = template.content.firstElementChild.cloneNode(true);
    row.querySelector("[data-remove-pair]").addEventListener("click", () => {
      row.remove();
      if (!list.children.length) add();
      box.dispatchEvent(new Event("input", { bubbles: true }));
    });
    list.append(row);
    return row;
  };
  box.querySelector("[data-add-pair]").addEventListener("click", () => add().querySelector("input").focus());
  add();
  const typed = box.dataset.typed === "1";
  const parse = (text) => {
    if (!typed) return text;
    if (/^-?\d+(\.\d+)?$/.test(text)) return Number(text);
    if (text === "true" || text === "false") return text === "true";
    if (text === "null") return null;
    return text;
  };
  return {
    collect() {
      const pairs = [...list.children]
        .map((row) => [row.querySelector("[data-pair-key]").value.trim(), row.querySelector("[data-pair-value]").value])
        .filter(([key]) => key);
      if (!pairs.length) return { value: undefined, files: [] };
      const shape = box.dataset.form;
      if (shape !== "object") return { value: pairs.map(([key, value]) => `${key}${shape}${value}`), files: [] };
      const object = {};
      for (const [key, value] of pairs) {
        const parsed = parse(value);
        if (key in object) object[key] = [].concat(object[key], parsed);
        else object[key] = parsed;
      }
      return { value: object, files: [] };
    },
  };
}

function setupOptions(box) {
  return {
    collect() {
      const values = [...box.querySelectorAll("input:checked")].map((input) => input.value);
      return { value: values.length ? values : undefined, files: [] };
    },
  };
}

function setupColors(box) {
  const list = box.querySelector(".rows");
  const template = box.querySelector("template");
  const add = (color) => {
    const row = template.content.firstElementChild.cloneNode(true);
    row.querySelector("[data-swatch]").value = color;
    row.querySelector("[data-color-value]").value = color;
    row.querySelector("[data-remove-color]").addEventListener("click", () => {
      row.remove();
      box.dispatchEvent(new Event("input", { bubbles: true }));
    });
    list.append(row);
  };
  box.querySelector("[data-add-color]").addEventListener("click", () => {
    add("#22c55e");
    box.dispatchEvent(new Event("input", { bubbles: true }));
  });
  add("#6366f1");
  add("#ec4899");
  return {
    collect() {
      const values = [...list.children].map((row) => {
        const color = row.querySelector("[data-color-value]").value.trim();
        const stop = row.querySelector("[data-stop]");
        return stop && stop.value.trim() ? `${color} ${stop.value.trim()}` : color;
      }).filter(Boolean);
      return { value: values.length ? values : undefined, files: [] };
    },
  };
}

function setupNumbers(box) {
  const list = box.querySelector(".rows");
  const empty = box.querySelector(".editor-empty");
  const rebuild = () => {
    const picker = pickerNamed(box.dataset.per);
    const files = picker ? picker.files() : [];
    const previous = [...list.querySelectorAll("input")].map((input) => input.value);
    list.replaceChildren(...files.map((file, index) => make("li", { className: "number-row" },
      make("span", { className: "number-name", textContent: file.name, title: file.name }),
      make("span", { className: "number-input" },
        make("input", { type: "number", step: "any", value: previous[index] || "", ariaLabel: `Value for ${file.name}` }),
        make("span", { className: "unit", textContent: box.dataset.unit })))));
    empty.hidden = files.length > 0;
  };
  document.addEventListener("files-changed", (event) => {
    if (event.detail.name === box.dataset.per) rebuild();
  });
  return {
    collect() {
      const values = [...list.querySelectorAll("input")].map((input) => input.value.trim());
      if (values.every((value) => value === "")) return { value: undefined, files: [] };
      if (values.some((value) => value === "")) throw new Error("Fill in a value for every file, or leave them all empty");
      return { value: values.map(Number), files: [] };
    },
  };
}

function setupTags(box) {
  const list = box.querySelector(".tag-list");
  const input = box.querySelector("input");
  const add = (text) => {
    const value = String(text).trim();
    if (!value) return;
    const chip = make("li", {}, make("span", { textContent: value }),
      make("button", {
        type: "button", className: "x", ariaLabel: `Remove ${value}`, textContent: "×",
        onclick: () => {
          chip.remove();
          box.dispatchEvent(new Event("input", { bubbles: true }));
        },
      }));
    chip.dataset.value = value;
    list.append(chip);
    box.dispatchEvent(new Event("input", { bubbles: true }));
  };
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || (event.key === "," && !event.shiftKey)) {
      event.preventDefault();
      add(input.value);
      input.value = "";
    } else if (event.key === "Backspace" && input.value === "" && list.lastElementChild) {
      list.lastElementChild.remove();
    }
  });
  input.addEventListener("paste", (event) => {
    const text = event.clipboardData.getData("text");
    if (!/[\n,]/.test(text)) return;
    event.preventDefault();
    event.stopPropagation();
    for (const part of text.split(/[\n,]/)) add(part);
  });
  box.addEventListener("click", (event) => {
    if (event.target === box || event.target === list) input.focus();
  });
  return {
    add,
    collect() {
      const values = [...list.children].map((chip) => chip.dataset.value);
      if (input.value.trim()) values.push(input.value.trim());
      return { value: values.length ? values : undefined, files: [] };
    },
  };
}

function setupFormFields(box) {
  const holder = box.querySelector(".subs");
  const empty = box.querySelector(".editor-empty");
  let fields = [];
  let token = 0;
  const load = async () => {
    const picker = primaryPicker();
    const file = picker && picker.files()[0];
    holder.replaceChildren();
    fields = [];
    if (!file) {
      empty.hidden = false;
      empty.textContent = "Choose a PDF form and its fields appear here to fill in.";
      return;
    }
    const mine = ++token;
    empty.hidden = false;
    empty.textContent = "Reading the form…";
    try {
      const blob = await post(`/run/${encodeURIComponent(form.dataset.tool)}?ephemeral=1`, bundle({ args: {} }, [{ field: picker.box.dataset.name, file }]));
      if (mine !== token) return;
      const { head } = await framedHead(blob);
      const listed = (head.data && head.data.fields) || [];
      empty.hidden = listed.length > 0;
      empty.textContent = "This PDF has no form fields to fill in.";
      for (const field of listed) {
        const options = field.options || field.states || [];
        let control;
        if (field.type === "checkbox") {
          const on = field.value != null && !["off", "false", "no", ""].includes(String(field.value).toLowerCase());
          control = make("input", { type: "checkbox", className: "switch", checked: on });
          control._original = on;
        } else if (options.length) {
          control = make("select", {}, make("option", { value: "", textContent: "Keep as is" }), ...options.map((option) => make("option", { value: option, textContent: option })));
          control._original = "";
        } else {
          control = make("input", { type: "text", value: field.value == null ? "" : String(field.value), spellcheck: false });
          if (field.max_length) control.maxLength = field.max_length;
          control._original = control.value;
        }
        control.disabled = Boolean(field.read_only);
        fields.push({ name: field.name, control });
        holder.append(field.type === "checkbox"
          ? make("label", { className: "sub check" }, control, make("span", { textContent: field.name }))
          : make("label", { className: "sub" }, make("span", { textContent: field.name }), control));
      }
    } catch (failure) {
      if (mine === token) empty.textContent = failure.message;
    }
  };
  document.addEventListener("files-changed", (event) => {
    const picker = primaryPicker();
    if (picker && event.detail.name === picker.box.dataset.name) load();
  });
  return {
    collect() {
      const values = {};
      for (const { name, control } of fields) {
        if (control.disabled) continue;
        if (control.type === "checkbox") {
          if (control.checked !== control._original) values[name] = control.checked;
        } else if (control.value !== control._original && control.value !== "") values[name] = control.value;
      }
      return { value: Object.keys(values).length ? values : undefined, files: [] };
    },
  };
}

function setupRows(box) {
  const name = box.dataset.name;
  const key = box.dataset.key;
  const template = box.dataset.template;
  const list = box.querySelector(".rows");
  const variants = [...box.querySelectorAll("template[data-variant]")].map((node) => ({
    index: Number(node.dataset.variant),
    value: node.dataset.value,
    mark: node.dataset.mark,
    label: node.dataset.label,
    node,
  }));
  const addRow = (variant) => {
    const row = variant.node.content.firstElementChild.cloneNode(true);
    row.dataset.variant = variant.index;
    for (const swatch of row.querySelectorAll("[data-swatch]")) swatch.value = "#000000";
    setupSubFiles(row);
    list.append(row);
    const first = row.querySelector(".subs [data-sub]");
    if (first && first.tagName !== "SPAN") first.focus({ preventScroll: true });
    row.scrollIntoView({ block: "nearest", behavior: "smooth" });
  };
  list.addEventListener("click", (event) => {
    const row = event.target.closest(".row");
    if (!row) return;
    if (event.target.closest("[data-remove]")) {
      row.remove();
      box.dispatchEvent(new Event("input", { bubbles: true }));
      return;
    }
    const move = event.target.closest("[data-move]");
    if (move) {
      const up = Number(move.dataset.move) < 0;
      const sibling = up ? row.previousElementSibling : row.nextElementSibling;
      if (sibling) {
        if (up) sibling.before(row);
        else sibling.after(row);
      }
    }
  });
  for (const button of box.querySelectorAll("[data-add]")) {
    button.addEventListener("click", () => addRow(variants[Number(button.dataset.add)]));
  }
  return {
    collect() {
      const rows = [...list.children];
      if (!rows.length) return { value: undefined, files: [] };
      const files = [];
      const value = rows.map((row, index) => {
        const variant = variants[Number(row.dataset.variant)];
        const object = {};
        const problems = [];
        const where = `${variant.label} ${index + 1}`;
        if (key) object[key] = variant.value;
        for (const node of row.querySelectorAll("[data-sub]")) {
          const sub = node.dataset.sub;
          const read = readSub(node, problems);
          if (node.dataset.type === "file") {
            if (!node._file) throw new Error(`${where}: choose a file`);
            files.push({ field: `/${name}/${index}/${sub}`, file: node._file });
          }
          if (read !== undefined) object[sub] = read;
        }
        if (problems.length) throw new Error(`${where}: ${problems[0]}`);
        if (!template) return object;
        return template.replace(/\{(\w+)\}/g, (_, field) => (object[field] ?? "")).trim();
      });
      return { value, files };
    },
  };
}

const SETUP = { record: setupRecord, pairs: setupPairs, options: setupOptions, colors: setupColors, numbers: setupNumbers, tags: setupTags, formfields: setupFormFields, rows: setupRows };

function primaryPicker() {
  const box = form && form.querySelector(".picker.primary");
  return box ? pickers.get(box) : null;
}

function field(name) {
  return form ? form.querySelector(`[data-field][data-name="${name}"]`) : null;
}

function setField(name, value) {
  const node = field(name);
  if (!node) return;
  node.value = value;
  node.dispatchEvent(new Event("input", { bubbles: true }));
}

function collect() {
  const args = {};
  const files = [];
  for (const node of form.querySelectorAll("[data-field]")) {
    if (node.parentElement.closest(".editor")) continue;
    const name = node.dataset.name;
    const kind = node.dataset.kind;
    const fallback = node.dataset.default || "";
    let value;
    if (kind === "file" || kind === "files") {
      for (const file of pickers.get(node).files()) files.push({ field: name, file });
      continue;
    }
    if (editors.has(node)) {
      const collected = editors.get(node).collect();
      files.push(...collected.files);
      value = collected.value;
    } else if (kind === "bool") value = node.checked === (fallback === "true") ? undefined : node.checked;
    else if (kind === "int" || kind === "float") value = node.value === "" ? undefined : Number(node.value);
    else if (kind === "choice") {
      const picked = node.matches("select") ? node.value : (node.querySelector("input:checked") || {}).value;
      value = !picked || picked === fallback ? undefined : picked;
    } else if (!node.disabled) value = node.value === "" ? undefined : node.value;
    if (value !== undefined) args[name] = value;
  }
  for (const [box, file] of attachments) files.push({ field: box.dataset.attach, file });
  return { args, files };
}

async function unpack(blob) {
  const { head, base } = await framedHead(blob);
  const part = (offset, size, type) => blob.slice(base + offset, base + offset + size, type);
  const files = head.files.map((file) => {
    const data = part(file.offset, file.size, file.type);
    const preview = file.preview ? part(file.preview.offset, file.preview.size, file.preview.type) : null;
    return {
      name: file.name,
      size: file.size,
      type: file.type,
      kind: file.view,
      blob: data,
      url: URL.createObjectURL(data),
      preview: preview ? URL.createObjectURL(preview) : null,
      job: null,
      index: file.index,
    };
  });
  return { html: head.html, data: head.data, files };
}

function release() {
  for (const file of results) {
    if (file.url && file.url.startsWith("blob:")) URL.revokeObjectURL(file.url);
    if (file.preview && file.preview.startsWith("blob:")) URL.revokeObjectURL(file.preview);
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

function createDocView(view, options = {}) {
  const thumbs = view.querySelector("[data-thumbs]");
  const pagesBox = view.querySelector("[data-pages]");
  const viewport = view.querySelector("[data-viewport]");
  const loading = view.querySelector("[data-loading]");
  const count = view.querySelector("[data-page-count]");
  const zoomLabel = form.querySelector("[data-zoom-level]");
  const state = { pages: [], zoom: null, current: 1, units: "pt" };
  let token = 0;

  const fitScale = () => {
    if (!state.pages.length) return 1;
    const widest = Math.max(...state.pages.map((page) => page.width));
    return Math.min(Math.max((viewport.clientWidth - 64) / widest, 0.1), state.units === "px" ? 1 : 1.6);
  };
  const scale = () => state.zoom ?? fitScale();
  const layout = () => {
    const factor = scale();
    for (const page of state.pages) {
      page.sheet.style.width = `${page.width * factor}px`;
      page.sheet.style.height = `${page.height * factor}px`;
    }
    if (zoomLabel) zoomLabel.textContent = `${Math.round(factor * (state.units === "pt" ? 100 / 0.75 * 0.75 : 100))}%`;
    if (options.onLayout) options.onLayout();
  };
  const setZoom = (value) => {
    const anchor = viewport.scrollTop / Math.max(viewport.scrollHeight, 1);
    state.zoom = value;
    layout();
    viewport.scrollTop = anchor * viewport.scrollHeight;
    report();
  };
  const report = () => {
    if (options.onReport) options.onReport(state);
  };
  const track = () => {
    const middle = viewport.getBoundingClientRect().top + viewport.clientHeight / 3;
    let best = 1;
    for (const [index, page] of state.pages.entries()) {
      if (page.sheet.getBoundingClientRect().top <= middle) best = index + 1;
    }
    if (best !== state.current) {
      state.current = best;
      for (const [index, page] of state.pages.entries()) page.thumb && page.thumb.setAttribute("aria-current", String(index + 1 === best));
      report();
    }
  };
  viewport.addEventListener("scroll", track, { passive: true });
  new ResizeObserver(() => {
    if (state.zoom == null) layout();
  }).observe(viewport);
  viewport.addEventListener("wheel", (event) => {
    if (!event.ctrlKey && !event.metaKey) return;
    event.preventDefault();
    setZoom(Math.min(Math.max(scale() * (event.deltaY < 0 ? 1.1 : 0.9), 0.1), 6));
  }, { passive: false });

  const goTo = (number) => {
    const page = state.pages[number - 1];
    if (!page) return;
    viewport.scrollTo({ top: page.sheet.offsetTop - 28, behavior: "smooth" });
  };

  const build = (pages) => {
    for (const page of state.pages) if (page.own) URL.revokeObjectURL(page.url);
    state.pages = pages;
    state.current = 1;
    pagesBox.replaceChildren(...pages.map((page, index) => {
      const overlay = svgNode("svg", { class: "overlay", viewBox: `0 0 ${page.width} ${page.height}`, preserveAspectRatio: "none" });
      page.overlay = overlay;
      page.number = index + 1;
      page.sheet = make("div", { className: "sheet" }, make("img", { src: page.url, alt: `Page ${index + 1}`, draggable: false }), overlay);
      page.sheet.dataset.page = index + 1;
      if (pages.length > 1) page.sheet.append(make("span", { className: "sheet-label", textContent: `Page ${index + 1}` }));
      return page.sheet;
    }));
    if (thumbs) {
      thumbs.replaceChildren(...pages.map((page, index) => {
        page.thumb = make("button", { type: "button", className: "thumb-card" }, make("span", { className: "thumb-frame" }, make("img", { src: page.url, alt: "", draggable: false })), make("span", { textContent: String(index + 1) }));
        page.thumb.dataset.page = index + 1;
        page.thumb.setAttribute("aria-current", String(index === 0));
        page.thumb.addEventListener("click", (event) => {
          if (options.onThumb && options.onThumb(index + 1, event) === false) return;
          goTo(index + 1);
        });
        return page.thumb;
      }));
    }
    if (count) count.textContent = pages.length === 1 ? "1 page" : `${pages.length} pages`;
    state.zoom = null;
    layout();
    if (options.onBuild) options.onBuild(state);
    report();
  };

  const loadPdf = async (file, note) => {
    const mine = ++token;
    loading.hidden = false;
    loading.textContent = note || "Rendering pages…";
    pagesBox.replaceChildren();
    if (thumbs) thumbs.replaceChildren();
    try {
      const blob = await pagesOf(file);
      if (mine !== token) return false;
      const { head, base } = await framedHead(blob);
      state.units = "pt";
      state.total = head.count;
      build(head.pages.map((page) => ({
        width: page.width,
        height: page.height,
        own: true,
        url: URL.createObjectURL(blob.slice(base + page.offset, base + page.offset + page.size, "image/jpeg")),
      })));
      loading.hidden = true;
      return true;
    } catch (failure) {
      if (mine === token) loading.textContent = failure.message;
      return false;
    }
  };

  const loadImage = (url) => new Promise((resolve) => {
    const mine = ++token;
    loading.hidden = false;
    loading.textContent = "Loading…";
    const image = new Image();
    image.onload = () => {
      if (mine !== token) return resolve(false);
      state.units = "px";
      build([{ width: image.naturalWidth, height: image.naturalHeight, url }]);
      loading.hidden = true;
      resolve(true);
    };
    image.onerror = () => {
      loading.textContent = "This image cannot be shown in the browser.";
      resolve(false);
    };
    image.src = url;
  });

  for (const button of form.querySelectorAll("[data-zoom]")) {
    button.addEventListener("click", () => {
      const action = button.dataset.zoom;
      if (action === "fit") setZoom(null);
      else setZoom(Math.min(Math.max(scale() * (action === "in" ? 1.2 : 1 / 1.2), 0.1), 6));
    });
  }

  return { state, loadPdf, loadImage, layout, goTo, scale, viewport, clear: () => { token++; build([]); loading.hidden = true; } };
}

function compress(numbers) {
  const sorted = [...new Set(numbers)].sort((a, b) => a - b);
  const parts = [];
  for (let index = 0; index < sorted.length; index++) {
    let end = index;
    while (end + 1 < sorted.length && sorted[end + 1] === sorted[end] + 1) end++;
    parts.push(end > index + 1 ? `${sorted[index]}-${sorted[end]}` : end === index + 1 ? `${sorted[index]},${sorted[end]}` : `${sorted[index]}`);
    index = end;
  }
  return parts.join(",");
}

function expand(text, total) {
  const picked = new Set();
  for (const part of String(text).split(",").map((item) => item.trim()).filter(Boolean)) {
    const range = /^(\d+)?-(\d+)?$/.exec(part);
    if (/^\d+$/.test(part)) picked.add(Number(part));
    else if (range) {
      const from = Number(range[1] || 1);
      const to = Number(range[2] || total);
      for (let page = Math.min(from, to); page <= Math.max(from, to); page++) picked.add(page);
    } else if (part === "all") for (let page = 1; page <= total; page++) picked.add(page);
    else if (part === "odd") for (let page = 1; page <= total; page += 2) picked.add(page);
    else if (part === "even") for (let page = 2; page <= total; page += 2) picked.add(page);
    else if (part === "last") picked.add(total);
  }
  return picked;
}

function setupPdfWorkspace() {
  const view = form.querySelector("[data-pdf-view]");
  const empty = form.querySelector("[data-empty]");
  const hint = form.querySelector("[data-rail-hint]");
  const pagesField = field("pages");
  const pageField = field("page");
  const rangesField = field("ranges");
  const orderField = field("order");
  const mode = pagesField && pagesField.dataset.kind === "text" ? "pages" : pageField ? "page" : rangesField ? "ranges" : orderField && orderField.dataset.kind === "text" ? "order" : null;
  let cuts = new Set();
  let order = [];
  const doc = createDocView(view, {
    onReport: (state) => status(state.pages.length ? `Page <b>${state.current}</b> of ${state.pages.length} · Zoom ${form.querySelector("[data-zoom-level]").textContent}` : null),
    onThumb: (number, event) => {
      if (mode === "pages") {
        const thumb = doc.state.pages[number - 1].thumb;
        thumb.classList.toggle("picked");
        const picked = doc.state.pages.filter((page) => page.thumb.classList.contains("picked")).map((page) => page.number);
        pagesField.value = picked.length ? compress(picked) : pagesField.dataset.default || "";
        pagesField.dispatchEvent(new Event("input", { bubbles: true }));
        return event.shiftKey ? false : true;
      }
      if (mode === "page") {
        for (const page of doc.state.pages) page.thumb.classList.toggle("picked", page.number === number);
        setField("page", String(number));
      }
      return true;
    },
    onBuild: (state) => {
      if (mode === "pages") syncPicks();
      if (mode === "ranges") drawCuts();
      if (mode === "order") {
        order = state.pages.map((page) => page.number);
        for (const page of state.pages) page.thumb.draggable = true;
      }
    },
  });
  const syncPicks = () => {
    const value = pagesField.value.trim();
    const picked = value === "" || value === pagesField.dataset.default ? new Set() : expand(value, doc.state.pages.length);
    for (const page of doc.state.pages) page.thumb.classList.toggle("picked", picked.has(page.number));
  };
  const drawCuts = () => {
    const thumbs = view.querySelector("[data-thumbs]");
    for (const old of thumbs.querySelectorAll(".cut")) old.remove();
    for (const page of doc.state.pages.slice(0, -1)) {
      const cut = make("button", { type: "button", className: `cut${cuts.has(page.number) ? " on" : ""}`, textContent: cuts.has(page.number) ? "Split here" : "Split", title: `Split after page ${page.number}` });
      cut.addEventListener("click", () => {
        if (cuts.has(page.number)) cuts.delete(page.number);
        else cuts.add(page.number);
        const total = doc.state.pages.length;
        const stops = [...cuts].sort((a, b) => a - b);
        const ranges = [];
        let start = 1;
        for (const stop of stops) {
          ranges.push(start === stop ? `${start}` : `${start}-${stop}`);
          start = stop + 1;
        }
        ranges.push(start === total ? `${start}` : `${start}-`);
        setField("ranges", stops.length ? ranges.join(",") : "");
        drawCuts();
      });
      page.thumb.after(cut);
    }
  };
  if (pagesField) pagesField.addEventListener("input", syncPicks);
  if (mode === "order") {
    sortable(view.querySelector("[data-thumbs]"), ".thumb-card", () => {
      order = [...view.querySelectorAll(".thumb-card")].map((thumb) => Number(thumb.dataset.page));
      setField("order", order.join(","));
    });
  }
  if (hint && mode) {
    hint.hidden = false;
    hint.textContent = {
      pages: `Click pages to choose them. None chosen means ${(pagesField && pagesField.dataset.default) || "the tool's default"}.`,
      page: "Click the page to use.",
      ranges: "Click Split between pages to cut the document there.",
      order: "Drag pages into the new order.",
    }[mode];
  }
  const cards = setupMultiFile();
  document.addEventListener("files-changed", async () => {
    const picker = primaryPicker();
    const files = picker ? picker.files() : [];
    empty.hidden = files.length > 0;
    showResultView(false);
    if (picker && picker.multiple && files.length > 1) {
      view.hidden = true;
      cards.show(true);
      status(`${files.length} files · ${bytes(files.reduce((sum, file) => sum + file.size, 0))}`);
      return;
    }
    cards.show(false);
    view.hidden = files.length === 0;
    cuts = new Set();
    if (files[0]) await doc.loadPdf(files[0]);
    else {
      doc.clear();
      status("No file yet");
    }
  });
  return {
    async showResult(file) {
      if (file && file.kind === "pdf") {
        view.hidden = false;
        await doc.loadPdf(file, "Rendering the result…");
        return true;
      }
      return false;
    },
    async showOriginal() {
      const picker = primaryPicker();
      const files = picker ? picker.files() : [];
      if (files.length === 1) await doc.loadPdf(files[0]);
    },
  };
}

function setupMultiFile() {
  const stage = form.querySelector("[data-stage]");
  let holder = stage.querySelector("[data-files-view]");
  if (!holder) {
    holder = make("div", { className: "files-view", hidden: true }, make("ul", { className: "file-cards" }));
    holder.dataset.filesView = "";
    stage.append(holder);
  }
  const list = holder.querySelector("ul");
  sortable(list, "li", () => {
    const picker = primaryPicker();
    picker.reorder([...list.children].map((card) => Number(card.dataset.index)));
  });
  const render = async () => {
    const picker = primaryPicker();
    if (!picker) return;
    const items = picker.items();
    list.replaceChildren(...items.map((item, index) => {
      const preview = make("div", { className: "preview", textContent: extension(item.file.name) });
      if (item.kind === "image") preview.replaceChildren(make("img", { src: item.url, alt: "" }));
      const card = make("li", { draggable: true }, preview, make("strong", { textContent: item.file.name, title: item.file.name }), make("small", { textContent: bytes(item.file.size) }));
      card.dataset.index = index;
      if (item.kind === "pdf") {
        if (!item.cover) {
          item.cover = pagesOf(item.file, 1).then(async (blob) => {
            const { head, base } = await framedHead(blob);
            const page = head.pages[0];
            return page ? URL.createObjectURL(blob.slice(base + page.offset, base + page.offset + page.size, "image/jpeg")) : null;
          }).catch(() => null);
        }
        item.cover.then((url) => {
          if (url) preview.replaceChildren(make("img", { src: url, alt: "" }));
        });
      }
      return card;
    }));
  };
  return {
    show(visible) {
      holder.hidden = !visible;
      if (visible) render();
    },
    render,
  };
}

function setupFilesWorkspace() {
  const empty = form.querySelector("[data-empty]");
  const cards = setupMultiFile();
  document.addEventListener("files-changed", () => {
    const picker = primaryPicker();
    const files = picker ? picker.files() : [];
    empty.hidden = files.length > 0;
    cards.show(files.length > 0);
    status(files.length ? `${files.length} file${files.length === 1 ? "" : "s"} · ${bytes(files.reduce((sum, file) => sum + file.size, 0))}` : "No file yet");
  });
  return {};
}

function setupImageWorkspace() {
  const view = form.querySelector("[data-image-view]");
  const empty = form.querySelector("[data-empty]");
  const image = form.querySelector("[data-image]");
  const frame = form.querySelector("[data-frame]");
  const overlay = form.querySelector("[data-overlay]");
  const viewport = view.querySelector("[data-viewport]");
  const strip = form.querySelector("[data-strip]");
  const dims = form.querySelector("[data-dims]");
  const zoomLabel = form.querySelector("[data-zoom-level]");
  const switcher = form.querySelector(".view-switch");
  const crop = ["x", "y", "width", "height"].every((name) => field(name)) && form.dataset.tool.includes("crop");
  const resize = !crop && field("width") && field("height");
  const rotate = field("angle") && field("flip");
  let natural = { width: 0, height: 0 };
  let zoom = null;
  let selected = 0;
  let previewUrl = null;
  let locked = true;

  const fit = () => Math.min((viewport.clientWidth - 56) / Math.max(natural.width, 1), (viewport.clientHeight - 56) / Math.max(natural.height, 1), 1);
  const layout = () => {
    const factor = zoom ?? fit();
    frame.style.width = `${natural.width * factor}px`;
    zoomLabel.textContent = `${Math.round(factor * 100)}%`;
    status(natural.width ? `<b>${natural.width} × ${natural.height}</b> px · Zoom ${Math.round(factor * 100)}%` : null);
  };
  new ResizeObserver(() => {
    if (zoom == null) layout();
  }).observe(viewport);
  for (const button of form.querySelectorAll("[data-zoom]")) {
    button.addEventListener("click", () => {
      const action = button.dataset.zoom;
      const factor = zoom ?? fit();
      zoom = action === "fit" ? null : Math.min(Math.max(factor * (action === "in" ? 1.25 : 0.8), 0.05), 8);
      layout();
    });
  }
  const show = (url, fallbackFile) => {
    image.onload = () => {
      natural = { width: image.naturalWidth, height: image.naturalHeight };
      dims.textContent = `${natural.width} × ${natural.height} px`;
      zoom = null;
      layout();
      drawCrop();
      updateResize();
    };
    image.onerror = async () => {
      if (!fallbackFile) return;
      try {
        const blob = await post(`/preview?name=${encodeURIComponent(fallbackFile.name)}`, fallbackFile);
        if (previewUrl) URL.revokeObjectURL(previewUrl);
        previewUrl = URL.createObjectURL(blob);
        fallbackFile = null;
        image.src = previewUrl;
      } catch {
        dims.textContent = "This image cannot be previewed";
      }
    };
    image.src = url;
  };
  const showSelected = () => {
    const picker = primaryPicker();
    const items = picker ? picker.items() : [];
    const item = items[selected] || items[0];
    if (!item) return;
    show(item.url, item.file);
    if (strip) for (const [index, button] of [...strip.children].entries()) button.setAttribute("aria-current", String(index === selected));
  };
  document.addEventListener("files-changed", () => {
    const picker = primaryPicker();
    const items = picker ? picker.items() : [];
    empty.hidden = items.length > 0;
    view.hidden = items.length === 0;
    showResultView(false);
    if (!items.length) {
      status("No file yet");
      return;
    }
    selected = Math.min(selected, items.length - 1);
    strip.hidden = items.length < 2;
    strip.replaceChildren(...items.map((item, index) => {
      const button = make("button", { type: "button", title: item.file.name }, item.kind === "image" ? make("img", { src: item.url, alt: "" }) : make("span", { textContent: extension(item.file.name) }));
      button.addEventListener("click", () => {
        selected = index;
        showSelected();
      });
      return button;
    }));
    showSelected();
  });

  const fieldNumber = (name) => {
    const node = field(name);
    return node && node.value !== "" ? Number(node.value) : null;
  };
  const drawCrop = () => {
    if (!crop || !natural.width) return;
    overlay.setAttribute("viewBox", `0 0 ${natural.width} ${natural.height}`);
    overlay.setAttribute("preserveAspectRatio", "none");
    overlay.replaceChildren();
    const x = fieldNumber("x") ?? 0;
    const y = fieldNumber("y") ?? 0;
    const width = fieldNumber("width") ?? natural.width;
    const height = fieldNumber("height") ?? natural.height;
    const shade = svgNode("path", { class: "crop-shade", "fill-rule": "evenodd", d: `M0 0H${natural.width}V${natural.height}H0Z M${x} ${y}H${x + width}V${y + height}H${x}Z` });
    const box = svgNode("rect", { class: "crop-box", x, y, width, height });
    box.dataset.handle = "move";
    overlay.append(shade, box);
    for (const [handle, hx, hy] of [["nw", x, y], ["ne", x + width, y], ["sw", x, y + height], ["se", x + width, y + height]]) {
      const size = Math.max(natural.width, natural.height) / 70;
      const knob = svgNode("rect", { class: "sel-handle", x: hx - size / 2, y: hy - size / 2, width: size, height: size });
      knob.dataset.handle = handle;
      overlay.append(knob);
    }
  };
  if (crop) {
    for (const name of ["x", "y", "width", "height"]) field(name).addEventListener("input", drawCrop);
    let drag = null;
    const point = (event) => {
      const rect = overlay.getBoundingClientRect();
      return [(event.clientX - rect.left) / rect.width * natural.width, (event.clientY - rect.top) / rect.height * natural.height];
    };
    overlay.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      overlay.setPointerCapture(event.pointerId);
      const start = point(event);
      const box = { x: fieldNumber("x") ?? 0, y: fieldNumber("y") ?? 0, width: fieldNumber("width") ?? natural.width, height: fieldNumber("height") ?? natural.height };
      const handle = event.target.dataset ? event.target.dataset.handle : null;
      const untouched = ["x", "y", "width", "height"].every((name) => field(name).value === "");
      drag = { start, box, handle: untouched || !handle ? "draw" : handle };
    });
    overlay.addEventListener("pointermove", (event) => {
      if (!drag) return;
      const [px, py] = point(event);
      const dx = px - drag.start[0];
      const dy = py - drag.start[1];
      let { x, y, width, height } = drag.box;
      if (drag.handle === "move") {
        x = Math.min(Math.max(x + dx, 0), natural.width - width);
        y = Math.min(Math.max(y + dy, 0), natural.height - height);
      } else if (drag.handle === "draw") {
        x = Math.min(px, drag.start[0]);
        y = Math.min(py, drag.start[1]);
        width = Math.abs(dx);
        height = Math.abs(dy);
      } else {
        if (drag.handle.includes("w")) { x += dx; width -= dx; }
        if (drag.handle.includes("e")) width += dx;
        if (drag.handle.includes("n")) { y += dy; height -= dy; }
        if (drag.handle.includes("s")) height += dy;
      }
      x = Math.max(0, Math.round(x));
      y = Math.max(0, Math.round(y));
      width = Math.max(1, Math.min(Math.round(width), natural.width - x));
      height = Math.max(1, Math.min(Math.round(height), natural.height - y));
      for (const [name, value] of Object.entries({ x, y, width, height })) field(name).value = value;
      drawCrop();
    });
    overlay.addEventListener("pointerup", () => {
      drag = null;
      field("width").dispatchEvent(new Event("input", { bubbles: true }));
    });
  } else {
    overlay.remove();
  }

  const updateResize = () => {
    if (!resize || !natural.width) return;
    const width = fieldNumber("width");
    const height = fieldNumber("height");
    const percent = fieldNumber("percent");
    let out = null;
    if (percent) out = [Math.round(natural.width * percent / 100), Math.round(natural.height * percent / 100)];
    else if (width && height) out = [width, height];
    else if (width) out = [width, Math.round(width * natural.height / natural.width)];
    else if (height) out = [Math.round(height * natural.width / natural.height), height];
    dims.textContent = out ? `${natural.width} × ${natural.height} → ${out[0]} × ${out[1]} px` : `${natural.width} × ${natural.height} px`;
  };
  if (resize) {
    const widthField = field("width");
    const heightField = field("height");
    const lock = make("label", { className: "sub check lock" }, make("input", { type: "checkbox", className: "switch", checked: true }), make("span", { textContent: "Keep proportions" }));
    lock.querySelector("input").addEventListener("change", (event) => { locked = event.target.checked; });
    heightField.closest(".field").after(lock);
    let syncing = false;
    const link = (source, target, ratio) => {
      source.addEventListener("input", () => {
        if (syncing || !locked || !natural.width || source.value === "") return updateResize();
        syncing = true;
        target.value = Math.max(1, Math.round(Number(source.value) * ratio()));
        target.dispatchEvent(new Event("input", { bubbles: true }));
        syncing = false;
        updateResize();
      });
    };
    link(widthField, heightField, () => natural.height / natural.width);
    link(heightField, widthField, () => natural.width / natural.height);
    const percentField = field("percent");
    if (percentField) percentField.addEventListener("input", updateResize);
  }

  if (rotate) {
    const apply = () => {
      const angle = Number(field("angle").value) || 0;
      const flipNode = field("flip");
      const flip = flipNode.matches("select") ? flipNode.value : (flipNode.querySelector("input:checked") || {}).value || "none";
      const sx = flip === "horizontal" || flip === "both" ? -1 : 1;
      const sy = flip === "vertical" || flip === "both" ? -1 : 1;
      frame.style.transform = `rotate(${angle}deg) scale(${sx}, ${sy})`;
    };
    form.addEventListener("input", (event) => {
      if (event.target.closest("[data-name=angle], [data-name=flip]")) apply();
    });
    form.addEventListener("change", (event) => {
      if (event.target.closest("[data-name=flip]")) apply();
    });
  }

  return {
    async showResult(file) {
      if (!file) return false;
      if (file.kind === "image") show(file.url);
      else if (file.preview) show(file.preview);
      else return false;
      frame.style.transform = "";
      overlay.style.display = "none";
      return true;
    },
    async showOriginal() {
      overlay.style.display = "";
      showSelected();
    },
    switcher,
  };
}

function setupMediaWorkspace() {
  const view = form.querySelector("[data-media-view]");
  const empty = form.querySelector("[data-empty]");
  const screen = form.querySelector("[data-screen]");
  const timeline = form.querySelector("[data-timeline]");
  const canvas = form.querySelector("[data-wave]");
  const selection = form.querySelector("[data-selection]");
  const playhead = form.querySelector("[data-playhead]");
  const markers = form.querySelector("[data-markers]");
  const time = form.querySelector("[data-time]");
  const rangeLabel = form.querySelector("[data-range]");
  const play = form.querySelector("[data-play]");
  const startField = field("start");
  const endField = field("end");
  const durationField = field("duration");
  const atField = field("at");
  let player = null;
  let length = 0;
  let peaks = null;
  let token = 0;

  const fraction = (seconds) => (length ? Math.min(Math.max(seconds / length, 0), 1) : 0);
  const value = (node) => (node && node.value !== "" ? Number(node.value) : null);
  const range = () => {
    const start = value(startField) ?? 0;
    let end = value(endField);
    if (end == null && value(durationField) != null) end = start + value(durationField);
    return [start, end ?? length];
  };
  const drawSelection = () => {
    if (!startField || !length) return;
    const [start, end] = range();
    selection.hidden = false;
    selection.style.left = `${fraction(start) * 100}%`;
    selection.style.width = `${Math.max(fraction(end) - fraction(start), 0) * 100}%`;
    rangeLabel.textContent = `${clock(start)} → ${clock(end)} (${clock(end - start)})`;
  };
  const drawWave = () => {
    const ratio = devicePixelRatio || 1;
    canvas.width = timeline.clientWidth * ratio;
    canvas.height = timeline.clientHeight * ratio;
    const context = canvas.getContext("2d");
    context.clearRect(0, 0, canvas.width, canvas.height);
    if (!peaks) return;
    context.fillStyle = getComputedStyle(root).getPropertyValue("--faint") || "#888";
    const middle = canvas.height / 2;
    const step = canvas.width / peaks.length;
    for (const [index, peak] of peaks.entries()) {
      const height = Math.max(1, peak * middle * 0.9);
      context.fillRect(index * step, middle - height, Math.max(step - 1, 1), height * 2);
    }
  };
  new ResizeObserver(drawWave).observe(timeline);
  const decode = async (file, mine) => {
    peaks = null;
    drawWave();
    if (file.size > WAVEFORM_BYTES) return;
    try {
      const AudioContextClass = window.AudioContext || window.webkitAudioContext;
      const context = new AudioContextClass();
      const buffer = await context.decodeAudioData(await (await blobOf(file)).arrayBuffer());
      context.close();
      if (mine !== token) return;
      const data = buffer.getChannelData(0);
      const bars = 600;
      const size = Math.floor(data.length / bars) || 1;
      peaks = Array.from({ length: bars }, (_, bar) => {
        let peak = 0;
        for (let index = bar * size; index < Math.min((bar + 1) * size, data.length); index += 8) peak = Math.max(peak, Math.abs(data[index]));
        return peak;
      });
      drawWave();
    } catch {
      peaks = null;
    }
  };
  const load = (url, file, isVideo) => {
    const mine = ++token;
    player = make(isVideo ? "video" : "audio", { src: url, controls: !isVideo, preload: "metadata", playsInline: true });
    screen.className = `screen${isVideo ? "" : " audio"}`;
    screen.replaceChildren(player);
    const settle = () => {
      length = player.duration;
      drawSelection();
      drawMarkers();
      status(`<b>${clock(length)}</b> long${isVideo && player.videoWidth ? ` · ${player.videoWidth} × ${player.videoHeight}` : ""}`);
    };
    player.addEventListener("loadedmetadata", () => {
      if (Number.isFinite(player.duration)) return settle();
      const found = () => {
        if (!Number.isFinite(player.duration)) return;
        player.removeEventListener("durationchange", found);
        player.currentTime = 0;
        settle();
      };
      player.addEventListener("durationchange", found);
      player.currentTime = Number.MAX_SAFE_INTEGER;
    });
    player.addEventListener("timeupdate", () => {
      playhead.style.left = `${fraction(player.currentTime) * 100}%`;
      time.textContent = clock(player.currentTime);
      if (player._stopAt != null && player.currentTime >= player._stopAt) {
        player.pause();
        player._stopAt = null;
      }
    });
    player.addEventListener("play", () => { play.querySelector("span").textContent = "Pause"; });
    player.addEventListener("pause", () => { play.querySelector("span").textContent = startField ? "Play selection" : "Play"; });
    if (file) decode(file, mine);
  };
  play.querySelector("span").textContent = startField ? "Play selection" : "Play";
  play.addEventListener("click", () => {
    if (!player) return;
    if (!player.paused) return player.pause();
    if (startField) {
      const [start, end] = range();
      player.currentTime = start;
      player._stopAt = end;
    }
    player.play();
  });
  if (atField) {
    const add = make("button", { type: "button", className: "btn small", textContent: "+ Frame at playhead" });
    add.addEventListener("click", () => {
      if (!player) return;
      const editor = editors.get(atField);
      if (editor && editor.add) editor.add(round(player.currentTime));
      drawMarkers();
    });
    play.after(add);
  }
  const drawMarkers = () => {
    if (!atField || !length) return;
    const values = [...atField.querySelectorAll(".tag-list li")].map((chip) => Number(chip.dataset.value)).filter(Number.isFinite);
    markers.replaceChildren(...values.map((seconds) => {
      const mark = make("span");
      mark.style.left = `${fraction(seconds) * 100}%`;
      return mark;
    }));
  };
  if (atField) atField.addEventListener("input", drawMarkers);
  for (const node of [startField, endField, durationField]) if (node) node.addEventListener("input", drawSelection);
  let dragging = null;
  const seconds = (event) => {
    const rect = timeline.getBoundingClientRect();
    return round(Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1) * length);
  };
  timeline.addEventListener("pointerdown", (event) => {
    if (!length) return;
    const handle = event.target.dataset ? event.target.dataset.handle : null;
    if (handle && startField) {
      dragging = handle;
      timeline.setPointerCapture(event.pointerId);
      event.preventDefault();
      return;
    }
    if (player) player.currentTime = seconds(event);
  });
  timeline.addEventListener("pointermove", (event) => {
    if (!dragging) return;
    const at = seconds(event);
    const [start, end] = range();
    if (dragging === "start") startField.value = Math.min(at, end - 0.1);
    else {
      endField.value = Math.max(at, start + 0.1);
      if (durationField) durationField.value = "";
    }
    if (player) player.currentTime = dragging === "start" ? Number(startField.value) : Number(endField.value);
    drawSelection();
  });
  timeline.addEventListener("pointerup", () => {
    if (!dragging) return;
    dragging = null;
    (startField || endField).dispatchEvent(new Event("input", { bubbles: true }));
  });

  document.addEventListener("files-changed", () => {
    const picker = primaryPicker();
    const item = picker ? picker.items()[0] : null;
    empty.hidden = Boolean(item);
    view.hidden = !item;
    if (!item) {
      status("No file yet");
      return;
    }
    load(item.url, item.file, item.kind === "video" || /\.(mp4|mov|mkv|webm|avi|m4v)$/i.test(item.file.name));
  });
  return {
    async showResult(file) {
      if (!file || (file.kind !== "video" && file.kind !== "audio")) return false;
      load(file.url, file, file.kind === "video");
      return true;
    },
    async showOriginal() {
      const picker = primaryPicker();
      const item = picker ? picker.items()[0] : null;
      if (item) load(item.url, item.file, item.kind === "video");
    },
  };
}

function setupEditorWorkspace() {
  const view = form.querySelector("[data-pdf-view]");
  const empty = form.querySelector("[data-empty]");
  const hint = form.querySelector("[data-tool-hint]");
  const propsTitle = form.querySelector("[data-props-title]");
  const propsBody = form.querySelector("[data-props-body]");
  const undoButton = form.querySelector("[data-undo]");
  const redoButton = form.querySelector("[data-redo]");
  const toolButtons = [...form.querySelectorAll(".toolstrip [data-tool]")];
  const isImage = form.dataset.category !== "pdf";
  const kinds = new Map([...form.querySelectorAll("template[data-object]")].map((node) => [node.dataset.object, {
    id: node.dataset.object,
    group: node.dataset.group,
    param: node.dataset.param,
    key: node.dataset.key,
    value: node.dataset.value,
    mark: node.dataset.mark,
    label: node.dataset.label,
    node,
  }]));
  const files = new Map();
  let objects = [];
  let pageOps = { rotate: {}, deleted: [], blanks: [] };
  let selected = null;
  let tool = "select";
  let past = [];
  let future = [];
  let nextId = 1;
  let draft = null;
  let viewingResult = false;

  const snapshot = () => JSON.stringify({ objects, pageOps });
  const restore = (text) => {
    const state = JSON.parse(text);
    objects = state.objects;
    pageOps = state.pageOps;
    if (selected && !objects.some((object) => object.id === selected)) selected = null;
    draw();
    renderProps();
    refreshThumbs();
  };
  let lastSaved = snapshot();
  const commit = () => {
    const now = snapshot();
    if (now === lastSaved) return;
    past.push(lastSaved);
    if (past.length > 200) past.shift();
    future = [];
    lastSaved = now;
    syncHistory();
  };
  const syncHistory = () => {
    undoButton.disabled = past.length === 0;
    redoButton.disabled = future.length === 0;
    const changes = objects.length + Object.keys(pageOps.rotate).length + pageOps.deleted.length + pageOps.blanks.length;
    status(null, changes ? `${changes} change${changes === 1 ? "" : "s"} · nothing is saved until you export` : "No changes yet");
  };
  const undo = () => {
    if (!past.length) return;
    future.push(snapshot());
    lastSaved = past.pop();
    restore(lastSaved);
    syncHistory();
  };
  const redo = () => {
    if (!future.length) return;
    past.push(snapshot());
    lastSaved = future.pop();
    restore(lastSaved);
    syncHistory();
  };
  undoButton.addEventListener("click", undo);
  redoButton.addEventListener("click", redo);

  const setTool = (name) => {
    tool = name;
    for (const button of toolButtons) button.setAttribute("aria-pressed", String(button.dataset.tool === name));
    form.classList.toggle("placing", name !== "select");
    const kind = kinds.get(name);
    hint.textContent = viewingResult ? "Showing the exported result. Switch to Original to keep editing." : !doc.state.pages.length
      ? `Choose ${isImage ? "an image" : "a PDF"} to start editing`
      : !kind ? "Click an item to select it, drag to move it, drag a corner to resize"
        : { point: `Click where the ${kind.label.toLowerCase()} should go`, area: `Drag to draw the ${kind.label.toLowerCase()}`, rects: `Drag across the text to ${kind.label.toLowerCase()}`, line: "Drag to draw the line", ink: "Draw freely with the pen" }[kind.mark] || "";
  };
  for (const button of toolButtons) button.addEventListener("click", () => setTool(button.dataset.tool));

  const doc = createDocView(view, {
    onBuild: () => {
      draw();
      refreshThumbs();
      renderProps();
      setTool(tool);
    },
    onLayout: () => draw(),
    onReport: (state) => {
      if (state.pages.length) status(`${isImage ? "" : `Page <b>${state.current}</b> of ${state.pages.length} · `}Zoom ${form.querySelector("[data-zoom-level]").textContent}${tool !== "select" && kinds.get(tool) ? ` · ${kinds.get(tool).label}` : ""}`);
      if (!selected) renderProps();
    },
  });

  const unit = () => (isImage ? "px" : "pt");
  const props = (object) => object.props || (object.props = {});
  const colorOf = (object, fallback) => props(object).color || props(object).fill || fallback;
  const bounds = (object) => {
    const c = object.coords;
    if (object.mark === "area" || object.mark === "rects") return [c.x, c.y, c.width, c.height];
    if (object.mark === "line") return [Math.min(c.x1, c.x2), Math.min(c.y1, c.y2), Math.abs(c.x2 - c.x1), Math.abs(c.y2 - c.y1)];
    if (object.mark === "ink") {
      const points = object.paths.flat();
      const xs = points.map((p) => p[0]);
      const ys = points.map((p) => p[1]);
      return [Math.min(...xs), Math.min(...ys), Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)];
    }
    if (object.value === "text") {
      const size = Number(props(object).font_size) || 12;
      const lines = String(props(object).text || "").split("\n");
      const width = Number(props(object).width) || Math.max(...lines.map((line) => line.length)) * size * 0.55;
      return [c.x, c.y, Math.max(width, size), lines.length * size * (Number(props(object).line_height) || 1.2)];
    }
    if (object.value === "note") return [c.x, c.y, 20, 20];
    return [c.x, c.y, 10, 10];
  };

  const shapeOf = (object, page) => {
    const group = svgNode("g", { class: "obj" });
    group.dataset.id = object.id;
    const c = object.coords;
    const p = props(object);
    const opacity = p.opacity != null ? p.opacity : 1;
    group.setAttribute("opacity", opacity);
    const stroke = (width) => Math.max(width || 1, page.width / 1200);
    if (object.mark === "area" || object.mark === "rects") {
      const [x, y, width, height] = [c.x, c.y, c.width, c.height];
      const value = object.value;
      if (value === "rect" || value === "rectangle" || value === "ellipse") {
        const fill = p.fill || "none";
        const line = (value === "rectangle" || value === "ellipse") && object.group === "pdf-annotate" ? p.color || "#e5484d" : p.stroke || (p.fill ? "none" : "#000000");
        const tag = value === "ellipse" ? svgNode("ellipse", { cx: x + width / 2, cy: y + height / 2, rx: width / 2, ry: height / 2 }) : svgNode("rect", { x, y, width, height });
        tag.setAttribute("fill", fill);
        tag.setAttribute("stroke", line);
        tag.setAttribute("stroke-width", stroke(Number(p.stroke_width || p.border_width) || 1));
        group.append(tag);
      } else if (value === "whiteout") {
        group.append(svgNode("rect", { x, y, width, height, fill: p.color || "#ffffff", stroke: "#c8c8c8", "stroke-width": stroke(0.6), "stroke-dasharray": `${stroke(2)} ${stroke(2)}` }));
      } else if (value === "area" || value === "region") {
        group.append(svgNode("rect", { x, y, width, height, fill: "#000000" }));
      } else if (value === "image") {
        const file = files.get(p.path_file);
        if (file) group.append(svgNode("image", { href: file.url, x, y, width, height, preserveAspectRatio: "none" }));
        else group.append(svgNode("rect", { x, y, width, height, fill: "rgba(99,102,241,0.12)", stroke: "#6366f1", "stroke-dasharray": "4 3", "stroke-width": stroke(1) }));
      } else if (value === "highlight") {
        group.append(svgNode("rect", { x, y, width, height, fill: p.color || "#ffd400", "fill-opacity": 0.4 }));
      } else if (value === "underline" || value === "strikeout" || value === "squiggly") {
        const yy = value === "strikeout" ? y + height / 2 : y + height;
        group.append(svgNode("rect", { x, y, width, height, fill: "transparent" }));
        group.append(svgNode("line", { x1: x, y1: yy, x2: x + width, y2: yy, stroke: p.color || (value === "strikeout" ? "#e5484d" : "#0068d6"), "stroke-width": stroke(1.5), "stroke-dasharray": value === "squiggly" ? `${stroke(3)} ${stroke(2)}` : null }));
      } else if (value === "freetext") {
        group.append(svgNode("rect", { x, y, width, height, fill: p.background || "transparent", stroke: p.border || "#888", "stroke-width": stroke(Number(p.border_width) || 1) }));
        const text = svgNode("text", { x: x + 4, y: y + (Number(p.font_size) || 12) + 2, "font-size": Number(p.font_size) || 12, fill: p.color || "#000000", "font-family": "Helvetica, Arial, sans-serif" });
        text.textContent = String(p.text || "").split("\n")[0];
        group.append(text);
      }
    } else if (object.mark === "point") {
      if (object.value === "text") {
        const size = Number(p.font_size) || 12;
        const family = p.font === "mono" ? "Courier, monospace" : "Helvetica, Arial, sans-serif";
        const leading = size * (Number(p.line_height) || 1.2);
        const width = Number(p.width) || 0;
        const anchor = p.align === "center" ? "middle" : p.align === "right" ? "end" : "start";
        const ax = anchor === "middle" ? c.x + width / 2 : anchor === "end" ? c.x + width : c.x;
        const text = svgNode("text", { x: ax, y: c.y + size * 0.72, "font-size": size, fill: p.color || "#000000", "font-family": family, "font-weight": p.font === "bold" ? 700 : 400, "text-anchor": anchor });
        if (p.rotate) text.setAttribute("transform", `rotate(${-Number(p.rotate)} ${c.x} ${c.y})`);
        for (const [index, line] of String(p.text || "Text").split("\n").entries()) {
          const span = svgNode("tspan", { x: ax, dy: index === 0 ? 0 : leading });
          span.textContent = line || " ";
          text.append(span);
        }
        group.append(text);
      } else if (object.value === "note") {
        group.append(svgNode("rect", { x: c.x, y: c.y, width: 20, height: 20, rx: 3, fill: p.color || "#ffd400", stroke: "#a07c00", "stroke-width": stroke(0.8) }));
        group.append(svgNode("path", { d: `M${c.x + 5} ${c.y + 7}h10M${c.x + 5} ${c.y + 11}h10M${c.x + 5} ${c.y + 15}h6`, stroke: "#5c4700", "stroke-width": stroke(1) }));
      }
    } else if (object.mark === "line") {
      group.append(svgNode("line", { x1: c.x1, y1: c.y1, x2: c.x2, y2: c.y2, stroke: p.color || "#000000", "stroke-width": stroke(Number(p.width) || 1), "stroke-linecap": "round" }));
    } else if (object.mark === "ink") {
      for (const path of object.paths) group.append(svgNode("polyline", { points: path.map((point) => point.join(",")).join(" "), fill: "none", stroke: colorOf(object, "#e5484d"), "stroke-width": stroke(Number(p.width) || 2), "stroke-linecap": "round", "stroke-linejoin": "round" }));
    }
    const [bx, by, bw, bh] = bounds(object);
    group.prepend(svgNode("rect", { class: "hit", x: bx, y: by, width: Math.max(bw, 4), height: Math.max(bh, 4) }));
    return group;
  };

  const draw = () => {
    if (viewingResult) {
      for (const page of doc.state.pages) page.overlay.replaceChildren();
      return;
    }
    for (const page of doc.state.pages) {
      page.overlay.replaceChildren();
      page.sheet.classList.toggle("deleted", pageOps.deleted.includes(page.number));
    }
    for (const object of objects) {
      const page = doc.state.pages[object.page - 1];
      if (!page) continue;
      page.overlay.append(shapeOf(object, page));
      if (object.id === selected) {
        const [x, y, width, height] = bounds(object);
        const pad = page.width / 300;
        page.overlay.append(svgNode("rect", { class: "sel-box", x: x - pad, y: y - pad, width: width + pad * 2, height: height + pad * 2 }));
        const knob = page.width / 90;
        const handles = object.mark === "area" || object.mark === "rects"
          ? [["nw", x, y], ["ne", x + width, y], ["sw", x, y + height], ["se", x + width, y + height]]
          : object.mark === "line" ? [["p1", object.coords.x1, object.coords.y1], ["p2", object.coords.x2, object.coords.y2]] : [];
        for (const [name, hx, hy] of handles) {
          const handle = svgNode("rect", { class: "sel-handle", x: hx - knob / 2, y: hy - knob / 2, width: knob, height: knob });
          handle.dataset.handle = name;
          handle.dataset.id = object.id;
          page.overlay.append(handle);
        }
      }
    }
    if (draft) draft.page.overlay.append(draft.node);
  };

  const refreshThumbs = () => {
    for (const page of doc.state.pages) {
      if (viewingResult) continue;
      if (!page.thumb) continue;
      const angle = pageOps.rotate[page.number] || 0;
      page.thumb.querySelector("img").style.transform = angle ? `rotate(${angle}deg)${angle % 180 ? " scale(0.72)" : ""}` : "";
      page.thumb.classList.toggle("deleted", pageOps.deleted.includes(page.number));
      let badge = page.thumb.querySelector(".badge");
      const text = pageOps.deleted.includes(page.number) ? "Deleted" : angle ? `${angle}°` : pageOps.blanks.some((blank) => blank.after === page.number) ? "+ blank after" : "";
      if (text && !badge) page.thumb.append(badge = make("span", { className: "badge" }));
      if (badge) {
        badge.textContent = text;
        badge.hidden = !text;
      }
    }
  };

  const select = (id) => {
    selected = id;
    draw();
    renderProps();
  };

  const coordInputs = (object) => {
    const names = { area: ["x", "y", "width", "height"], rects: ["x", "y", "width", "height"], point: ["x", "y"], line: ["x1", "y1", "x2", "y2"] }[object.mark] || [];
    if (!names.length) return null;
    const labels = { x: "X", y: "Y", width: "Width", height: "Height", x1: "From X", y1: "From Y", x2: "To X", y2: "To Y" };
    return make("div", { className: "coords" }, ...names.map((name) => {
      const input = make("input", { type: "number", step: "any", value: round(object.coords[name]) });
      input.addEventListener("input", () => {
        if (input.value === "") return;
        object.coords[name] = Number(input.value);
        draw();
      });
      input.addEventListener("change", commit);
      return make("label", { className: "coord" }, make("span", { textContent: `${labels[name]} (${unit()})` }), input);
    }));
  };

  const renderProps = () => {
    const object = objects.find((item) => item.id === selected);
    if (!object) {
      propsTitle.textContent = isImage ? "Image" : "Document";
      const page = doc.state.pages[doc.state.current - 1];
      if (!page) {
        propsBody.replaceChildren(make("p", { className: "props-empty", textContent: `Choose ${isImage ? "an image" : "a PDF"} to start.` }));
        return;
      }
      const facts = isImage
        ? [["Size", `${page.width} × ${page.height} px`]]
        : [["Page", `${doc.state.current} of ${doc.state.pages.length}`], ["Size", `${round(page.width)} × ${round(page.height)} pt`], ["", `${Math.round(page.width * 0.3528)} × ${Math.round(page.height * 0.3528)} mm`], ["Rotation", `${pageOps.rotate[doc.state.current] || 0}° on export`]];
      const list = make("ul", { className: "changes" }, ...objects.map((item) => {
        const row = make("li", {}, make("strong", { textContent: kinds.get(item.kind).label }), make("span", { textContent: isImage ? "" : `page ${item.page}` }));
        row.addEventListener("click", () => {
          doc.goTo(item.page);
          select(item.id);
        });
        return row;
      }));
      propsBody.replaceChildren(
        make("dl", { className: "doc-facts" }, ...facts.map(([term, value]) => make("div", {}, make("dt", { textContent: term }), make("dd", { textContent: value })))),
        objects.length ? make("p", { className: "props-empty", textContent: `${objects.length} item${objects.length === 1 ? "" : "s"} added. Select one to change it.` }) : make("p", { className: "props-empty", textContent: "Pick a tool above, then click or drag on the page." }),
        list,
      );
      return;
    }
    const kind = kinds.get(object.kind);
    propsTitle.textContent = kind.label;
    const body = kind.node.content.cloneNode(true);
    const holder = make("div", {});
    holder.append(body);
    for (const node of holder.querySelectorAll("[data-sub]")) {
      const sub = node.dataset.sub;
      const value = props(object)[sub];
      if (node.dataset.type === "bool") node.checked = Boolean(value);
      else if (node.dataset.type === "file") {
        setupSubFiles(holder);
        node.querySelector(".sub-file-name").textContent = value ? files.get(props(object).path_file)?.name || "" : "";
      } else if (value != null) node.value = value;
      const swatch = node.parentElement && node.parentElement.querySelector("[data-swatch]");
      if (swatch && /^#[0-9a-f]{6}$/i.test(String(value || ""))) swatch.value = value;
    }
    setupSubFiles(holder);
    holder.addEventListener("input", (event) => {
      const node = event.target.closest("[data-sub]");
      if (!node) return;
      const sub = node.dataset.sub;
      if (node.dataset.type === "file") {
        const file = node._file;
        if (file) {
          const id = `file-${nextId++}`;
          files.set(id, { file, url: URL.createObjectURL(file), name: file.name });
          props(object).path_file = id;
          props(object).path = file.name;
        }
      } else {
        const problems = [];
        const value = readSub(node, problems);
        if (value === undefined) delete props(object)[sub];
        else props(object)[sub] = value;
      }
      draw();
    });
    holder.addEventListener("change", commit);
    const remove = make("button", { type: "button", className: "btn small", textContent: "Delete" });
    remove.addEventListener("click", () => removeSelected());
    const done = make("button", { type: "button", className: "btn ghost small", textContent: "Done" });
    done.addEventListener("click", () => select(null));
    const where = coordInputs(object);
    propsBody.replaceChildren(holder, where ? make("p", { className: "props-empty", textContent: "Position" }) : null, where, make("div", { className: "props-actions" }, remove, done));
    const first = holder.querySelector("textarea[data-sub=text], input[data-sub=text]");
    if (first && object.fresh) {
      first.focus();
      first.select();
      object.fresh = false;
    }
  };

  const removeSelected = () => {
    if (!selected) return;
    objects = objects.filter((object) => object.id !== selected);
    selected = null;
    commit();
    draw();
    renderProps();
  };

  const pointOf = (page, event) => {
    const rect = page.overlay.getBoundingClientRect();
    return [
      round(Math.min(Math.max((event.clientX - rect.left) / rect.width * page.width, 0), page.width)),
      round(Math.min(Math.max((event.clientY - rect.top) / rect.height * page.height, 0), page.height)),
    ];
  };

  const create = (kind, page, coords, extra = {}) => {
    const object = { id: `o${nextId++}`, kind: kind.id, group: kind.group, mark: kind.mark, value: kind.value, page: page.number, coords, paths: extra.paths || [], props: {}, fresh: true };
    if (kind.value === "text") Object.assign(object.props, { text: "Text", font_size: Math.round(page.width / 40) });
    if (kind.value === "note") object.props.text = "Note";
    if (kind.value === "freetext") object.props.text = "Text";
    objects.push(object);
    commit();
    if (kind.mark !== "ink") setTool("select");
    select(object.id);
  };

  let gesture = null;
  view.addEventListener("pointerdown", (event) => {
    const sheet = event.target.closest(".sheet");
    if (!sheet || event.button !== 0 || viewingResult) return;
    const page = doc.state.pages[Number(sheet.dataset.page) - 1];
    const [x, y] = pointOf(page, event);
    const kind = kinds.get(tool);
    sheet.querySelector(".overlay").setPointerCapture(event.pointerId);
    event.preventDefault();
    if (kind) {
      gesture = { type: "draw", kind, page, start: [x, y], points: [[x, y]] };
      if (kind.mark !== "point") {
        const node = kind.mark === "line" ? svgNode("line", { class: "draft" }) : kind.mark === "ink" ? svgNode("polyline", { class: "draft" }) : svgNode("rect", { class: "draft" });
        draft = { page, node };
        draw();
      }
      return;
    }
    const handle = event.target.dataset && event.target.dataset.handle;
    const hit = event.target.closest(".obj, .sel-handle");
    const id = hit ? hit.dataset.id : null;
    if (!id) {
      select(null);
      return;
    }
    if (id !== selected) select(id);
    const object = objects.find((item) => item.id === id);
    gesture = { type: handle ? "resize" : "move", handle, object, page, start: [x, y], coords: { ...object.coords }, paths: JSON.parse(JSON.stringify(object.paths)) };
  });
  view.addEventListener("pointermove", (event) => {
    if (!gesture) return;
    const [x, y] = pointOf(gesture.page, event);
    if (gesture.type === "draw") {
      const [sx, sy] = gesture.start;
      if (!draft) return;
      if (gesture.kind.mark === "line") for (const [key, value] of Object.entries({ x1: sx, y1: sy, x2: x, y2: y })) draft.node.setAttribute(key, value);
      else if (gesture.kind.mark === "ink") {
        gesture.points.push([x, y]);
        draft.node.setAttribute("points", gesture.points.map((point) => point.join(",")).join(" "));
      } else for (const [key, value] of Object.entries({ x: Math.min(x, sx), y: Math.min(y, sy), width: Math.abs(x - sx), height: Math.abs(y - sy) })) draft.node.setAttribute(key, value);
      return;
    }
    const dx = x - gesture.start[0];
    const dy = y - gesture.start[1];
    const object = gesture.object;
    const base = gesture.coords;
    if (gesture.type === "move") {
      if (object.mark === "line") Object.assign(object.coords, { x1: base.x1 + dx, y1: base.y1 + dy, x2: base.x2 + dx, y2: base.y2 + dy });
      else if (object.mark === "ink") object.paths = gesture.paths.map((path) => path.map(([px, py]) => [round(px + dx), round(py + dy)]));
      else Object.assign(object.coords, { x: round(base.x + dx), y: round(base.y + dy) });
    } else if (gesture.handle === "p1") Object.assign(object.coords, { x1: x, y1: y });
    else if (gesture.handle === "p2") Object.assign(object.coords, { x2: x, y2: y });
    else {
      let { x: left, y: top, width, height } = base;
      if (gesture.handle.includes("w")) { left += dx; width -= dx; }
      if (gesture.handle.includes("e")) width += dx;
      if (gesture.handle.includes("n")) { top += dy; height -= dy; }
      if (gesture.handle.includes("s")) height += dy;
      Object.assign(object.coords, { x: round(Math.min(left, left + width)), y: round(Math.min(top, top + height)), width: round(Math.abs(width)), height: round(Math.abs(height)) });
    }
    draw();
  });
  view.addEventListener("pointerup", (event) => {
    if (!gesture) return;
    const done = gesture;
    gesture = null;
    if (done.type !== "draw") {
      commit();
      renderProps();
      return;
    }
    const [x, y] = pointOf(done.page, event);
    const [sx, sy] = done.start;
    draft = null;
    const small = done.page.width / 80;
    const kind = done.kind;
    if (kind.mark === "point") create(kind, done.page, { x: sx, y: sy });
    else if (kind.mark === "line") {
      if (Math.hypot(x - sx, y - sy) < small) return draw();
      create(kind, done.page, { x1: sx, y1: sy, x2: x, y2: y });
    } else if (kind.mark === "ink") {
      if (done.points.length < 2) return draw();
      create(kind, done.page, {}, { paths: [done.points] });
    } else {
      let width = Math.abs(x - sx);
      let height = Math.abs(y - sy);
      let left = Math.min(x, sx);
      let top = Math.min(y, sy);
      if (width < small && height < small) {
        width = round(done.page.width / 4);
        height = round(kind.mark === "rects" ? done.page.width / 50 : done.page.width / 8);
        left = Math.min(sx, done.page.width - width);
        top = Math.min(sy, done.page.height - height);
      }
      create(kind, done.page, { x: left, y: top, width, height });
    }
  });

  addEventListener("keydown", (event) => {
    if (typing()) return;
    const command = event.metaKey || event.ctrlKey;
    if (command && event.key.toLowerCase() === "z") {
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
    } else if (command && event.key.toLowerCase() === "y") {
      event.preventDefault();
      redo();
    } else if ((event.key === "Delete" || event.key === "Backspace") && selected) {
      event.preventDefault();
      removeSelected();
    } else if (event.key === "Escape") {
      setTool("select");
      select(null);
    } else if (event.key.toLowerCase() === "v" && !command) setTool("select");
    else if (selected && event.key.startsWith("Arrow")) {
      event.preventDefault();
      const object = objects.find((item) => item.id === selected);
      const step = event.shiftKey ? 10 : 1;
      const dx = event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0;
      const dy = event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0;
      if (object.mark === "line") Object.assign(object.coords, { x1: object.coords.x1 + dx, y1: object.coords.y1 + dy, x2: object.coords.x2 + dx, y2: object.coords.y2 + dy });
      else if (object.mark === "ink") object.paths = object.paths.map((path) => path.map(([px, py]) => [px + dx, py + dy]));
      else Object.assign(object.coords, { x: object.coords.x + dx, y: object.coords.y + dy });
      commit();
      draw();
      renderProps();
    }
  });

  for (const button of form.querySelectorAll("[data-page-op]")) {
    button.addEventListener("click", () => {
      const page = doc.state.current;
      if (!doc.state.pages.length) return;
      const op = button.dataset.pageOp;
      if (op === "rotate-left" || op === "rotate-right") {
        const angle = ((pageOps.rotate[page] || 0) + (op === "rotate-left" ? -90 : 90) + 360) % 360;
        if (angle) pageOps.rotate[page] = angle;
        else delete pageOps.rotate[page];
      } else if (op === "delete") {
        pageOps.deleted = pageOps.deleted.includes(page) ? pageOps.deleted.filter((item) => item !== page) : [...pageOps.deleted, page];
      } else if (op === "blank") {
        pageOps.blanks.push({ after: page, size: "a4" });
      }
      commit();
      refreshThumbs();
      draw();
      renderProps();
    });
  }
  if (isImage) for (const node of form.querySelectorAll(".rail, [data-page-op]")) node.hidden = true;

  document.addEventListener("files-changed", async () => {
    const picker = primaryPicker();
    const item = picker ? picker.items()[0] : null;
    empty.hidden = Boolean(item);
    view.hidden = !item;
    showResultView(false);
    objects = [];
    pageOps = { rotate: {}, deleted: [], blanks: [] };
    past = [];
    future = [];
    selected = null;
    lastSaved = snapshot();
    syncHistory();
    if (!item) {
      doc.clear();
      setTool("select");
      renderProps();
      return;
    }
    if (isImage) await doc.loadImage(item.url);
    else await doc.loadPdf(item.file);
    setTool(tool === "select" && kinds.size ? "select" : tool);
  });

  const encode = (object, index) => {
    const kind = kinds.get(object.kind);
    const out = {};
    if (kind.key) out[kind.key] = kind.value;
    const c = object.coords;
    if (object.mark === "rects") out.rects = [[c.x, c.y, c.width, c.height]];
    else if (object.mark === "ink") out.paths = object.paths;
    else Object.assign(out, c);
    if (!isImage) out.page = object.page;
    for (const [name, value] of Object.entries(object.props)) {
      if (name === "path_file") continue;
      out[name] = value;
    }
    return out;
  };

  return {
    plan(sideArgs) {
      const picker = primaryPicker();
      const file = picker && picker.files()[0];
      if (!file) throw new Error(`Choose ${isImage ? "an image" : "a PDF"} first`);
      const groups = new Map();
      for (const object of objects) {
        const kind = kinds.get(object.kind);
        if (!groups.has(kind.group)) groups.set(kind.group, { tool: kind.group, param: kind.param, items: [] });
        groups.get(kind.group).items.push(object);
      }
      const order = ["pdf-redact", "image-redact", "pdf-annotate", "pdf-edit"];
      const own = form.dataset.tool;
      if (!groups.has(own) && Object.keys(sideArgs).length) groups.set(own, { tool: own, param: null, items: [] });
      const hasPageOps = Object.keys(pageOps.rotate).length || pageOps.deleted.length || pageOps.blanks.length;
      if (hasPageOps && !groups.has("pdf-edit")) groups.set("pdf-edit", { tool: "pdf-edit", param: "operations", items: [] });
      if (!groups.size) throw new Error("Nothing to export yet. Pick a tool and add something to the page.");
      const steps = [];
      const uploads = [];
      for (const name of order.filter((tool) => groups.has(tool)).concat([...groups.keys()].filter((tool) => !order.includes(tool)))) {
        const group = groups.get(name);
        const args = name === own ? { ...sideArgs } : {};
        if (name === "pdf-annotate") args.action = "add";
        const stepIndex = steps.length;
        if (group.param) {
          const drawn = group.items.filter((object) => object.mark !== "none");
          let list = drawn.map(encode);
          if (name === "image-redact") list = drawn.map((object) => `${Math.round(object.coords.x)},${Math.round(object.coords.y)},${Math.round(object.coords.width)},${Math.round(object.coords.height)}`);
          if (name === "pdf-edit") {
            for (const [index, object] of drawn.entries()) {
              if (object.value === "image") {
                const ref = files.get(object.props.path_file);
                if (!ref) throw new Error("Choose a picture for each image you placed");
                list[index].path = "";
                uploads.push({ field: `/steps/${stepIndex}/args/operations/${index}/path`, file: ref.file });
              }
            }
            for (const [page, angle] of Object.entries(pageOps.rotate)) list.push({ op: "rotate", page: Number(page), angle: angle > 180 ? angle - 360 : angle });
            for (const page of [...pageOps.deleted].sort((a, b) => b - a)) list.push({ op: "delete", page });
            for (const blank of [...pageOps.blanks].sort((a, b) => b.after - a.after)) list.push({ op: "blank", after: blank.after, size: blank.size });
          }
          if (list.length) args[group.param] = list;
        }
        steps.push({ tool: name, args });
      }
      const multiple = picker.multiple;
      steps[0].args.input = multiple ? [""] : "";
      uploads.unshift({ field: multiple ? "/steps/0/args/input/0" : "/steps/0/args/input", file });
      return { manifest: { steps }, files: uploads };
    },
    async showResult(file) {
      if (!file) return false;
      if (file.kind !== "pdf" && file.kind !== "image") return false;
      viewingResult = true;
      form.classList.add("viewing-result");
      hint.textContent = "Showing the exported result. Switch to Original to keep editing.";
      if (file.kind === "pdf") await doc.loadPdf(file, "Rendering the result…");
      else await doc.loadImage(file.url);
      draw();
      return true;
    },
    async showOriginal() {
      const picker = primaryPicker();
      const item = picker ? picker.items()[0] : null;
      viewingResult = false;
      form.classList.remove("viewing-result");
      if (!item) return;
      if (isImage) await doc.loadImage(item.url);
      else await doc.loadPdf(item.file);
      draw();
      setTool(tool);
    },
  };
}

let stageApi = null;
let resultFile = null;

function showResultView(result) {
  const switcher = form && form.querySelector(".view-switch");
  if (!switcher) return;
  if (!result && !resultFile) switcher.hidden = true;
  for (const button of switcher.querySelectorAll("button")) button.setAttribute("aria-pressed", String((button.dataset.show === "result") === Boolean(result)));
  form.classList.toggle("showing-result", Boolean(result));
}

if (form) {
  for (const box of form.querySelectorAll(".picker")) setupPicker(box);
  const attachSetters = new Map();
  for (const box of form.querySelectorAll("[data-attach]")) attachSetters.set(box, setupAttach(box));
  for (const box of form.querySelectorAll(".editor[data-kind]")) {
    const setup = SETUP[box.dataset.kind];
    if (setup) editors.set(box, setup(box));
  }
  setupSubFiles(form.querySelector(".side") || form);
  const mainText = form.querySelector("[data-main]");
  const mainAttach = mainText && mainText.parentElement.querySelector("[data-attach]");
  const primary = primaryPicker();
  const empty = form.querySelector("[data-empty]");

  stageApi = {
    editor: setupEditorWorkspace,
    pdf: setupPdfWorkspace,
    image: setupImageWorkspace,
    media: setupMediaWorkspace,
    files: setupFilesWorkspace,
  }[workspace]?.() || null;

  const takeFiles = (files) => {
    if (primary) {
      primary.add(files);
      return true;
    }
    if (mainAttach) {
      attachSetters.get(mainAttach)(files[0]);
      return true;
    }
    return false;
  };
  if (empty) empty.querySelector("[data-pick-primary]").addEventListener("click", () => primary.input.click());
  addEventListener("dragover", (event) => {
    if (!event.dataTransfer || ![...event.dataTransfer.types].includes("Files")) return;
    if (!primary && !mainAttach) return;
    event.preventDefault();
    if (empty) empty.classList.add("over");
  });
  addEventListener("dragleave", (event) => {
    if (empty && !event.relatedTarget) empty.classList.remove("over");
  });
  addEventListener("drop", (event) => {
    if (!event.dataTransfer || !event.dataTransfer.files.length) return;
    if (!primary && !mainAttach) return;
    event.preventDefault();
    if (empty) empty.classList.remove("over");
    takeFiles(Array.from(event.dataTransfer.files));
  });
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
    mainText.dispatchEvent(new Event("input", { bubbles: true }));
    mainText.focus();
  });

  const run = form.querySelector("[data-run]");
  const download = form.querySelector("[data-download]");
  const output = form.querySelector("[data-output]");
  const sideOutput = form.querySelector("[data-side-output]");
  const sideResult = form.querySelector("[data-side-result]");
  const liveState = form.querySelector("[data-live-state]");
  const switcher = form.querySelector(".view-switch");
  const live = form.hasAttribute("data-live");
  const cancel = form.querySelector("[data-cancel]");
  let running = 0;
  let activeJob = null;

  const busy = (on) => {
    if (on) {
      run.style.minWidth = `${run.offsetWidth}px`;
      run.dataset.label = run.dataset.label || run.textContent;
      run.disabled = true;
      run.classList.add("busy");
      return;
    }
    run.disabled = false;
    run.classList.remove("busy", "measured");
    run.style.removeProperty("--done");
    if (run.dataset.label) run.textContent = run.dataset.label;
    run.style.minWidth = "";
    if (cancel) cancel.hidden = true;
  };

  const showProgress = (info) => {
    if (info.state !== "running") return;
    const progress = info.progress || {};
    const share = progress.total ? Math.min(progress.done / progress.total, 1) : null;
    const parts = [];
    if (share != null) {
      const percent = `${Math.floor(share * 100)}%`;
      run.classList.add("measured");
      run.style.setProperty("--done", `${share * 100}%`);
      run.textContent = percent;
      parts.push(percent);
    }
    if (progress.message) parts.push(progress.message.replace(/\d+/g, (digits) => Number(digits).toLocaleString()));
    if (!parts.length) parts.push("Working on it…");
    const left = share && share > 0.01 && info.elapsed_ms > 3000 ? remaining(info.elapsed_ms * (1 - share) / share) : null;
    parts.push(left || span(info.elapsed_ms));
    status(null, parts.join(" · "));
    if (cancel) cancel.hidden = false;
  };

  const pointAt = (id) => {
    const url = new URL(location.href);
    if (id) url.searchParams.set("job", id);
    else url.searchParams.delete("job");
    history.replaceState(null, "", url);
  };

  if (cancel) {
    cancel.addEventListener("click", () => {
      if (!activeJob) return;
      cancel.hidden = true;
      status(null, "Stopping…");
      jobAction(activeJob, "cancel").catch(() => null);
    });
  }

  const present = async (unpacked, quiet) => {
    release();
    results = unpacked.files;
    resultFile = results[0] || null;
    const html = unpacked.html;
    if (output) {
      output.innerHTML = html;
      hydrate(output);
      const first = results[0];
      if (first && (first.kind === "image" || first.preview)) output.prepend(make("img", { className: "live-preview", src: first.kind === "image" ? first.url : first.preview, alt: "" }));
    } else {
      sideResult.innerHTML = html;
      hydrate(sideResult);
      sideOutput.hidden = false;
      if (!quiet) sideOutput.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
    if (results.length === 1) {
      download.hidden = false;
      download.href = results[0].url;
      download.download = results[0].name;
      download.textContent = `Download ${extension(results[0].name).toUpperCase()}`;
    } else download.hidden = true;
    if (stageApi && stageApi.showResult && resultFile) {
      const shown = await stageApi.showResult(resultFile);
      if (shown && switcher) {
        switcher.hidden = false;
        showResultView(true);
      }
    }
  };

  const failed = (failure, quiet) => {
    if (failure.kind === "Cancelled") {
      status(null, "Stopped");
      return;
    }
    if (quiet && output) {
      output.innerHTML = "";
      output.append(make("p", { className: "placeholder", textContent: failure.message }));
    } else showError(failure.message);
    status(null, "Something went wrong");
  };

  const jobLink = form.querySelector("[data-job-link]");
  const showJob = (id) => {
    if (!jobLink) return;
    jobLink.hidden = !id;
    if (id) jobLink.href = `/jobs/${encodeURIComponent(id)}`;
  };

  const follow = async (id, mine) => {
    activeJob = id;
    pointAt(id);
    showJob(id);
    busy(true);
    setRunning(Math.max(Number(runningBadge ? runningBadge.textContent : 0), 1));
    try {
      let info = await getJob(id);
      while (info.state === "running") {
        if (mine !== running) return;
        showProgress(info);
        await sleep(600);
        info = await getJob(id);
      }
      if (mine !== running) return;
      if (info.state === "done") {
        await present(fromJob(info), false);
        status(null, `Done in ${span(info.elapsed_ms)}`);
      } else if (info.state === "cancelled") status(null, "Stopped");
      else {
        showError(info.error || "The job failed");
        status(null, "Something went wrong");
      }
    } catch (failure) {
      if (mine === running) failed(failure, false);
    } finally {
      if (activeJob === id) activeJob = null;
      if (mine === running) busy(false);
      refreshRunning();
    }
  };

  const execute = async (quiet) => {
    const mine = ++running;
    showError("");
    let request;
    try {
      if (workspace === "editor") {
        const side = collect();
        request = stageApi.plan(side.args);
        request.files.push(...side.files.filter((entry) => entry.field !== primary.box.dataset.name));
      } else {
        const parts = collect();
        request = { manifest: { args: parts.args }, files: parts.files };
      }
    } catch (failure) {
      if (!quiet) showError(failure.message);
      return;
    }
    const keep = !(quiet || live);
    if (!quiet) busy(true);
    if (liveState) {
      liveState.textContent = "Working";
      liveState.classList.add("busy");
    }
    if (output) output.classList.add("stale");
    const total = request.files.reduce((sum, { file }) => sum + (stored.has(file) ? 0 : file.size), 0);
    const started = performance.now();
    try {
      const url = `/run/${encodeURIComponent(form.dataset.tool)}${keep ? "" : "?ephemeral=1"}`;
      const reply = await post(url, bundle(request.manifest, request.files), (share) => {
        if (quiet) return;
        if (total > 1024 * 1024 && share < 1) status(null, `Sending files, ${Math.round(share * 100)}% of ${bytes(total)}`);
        else status(null, "Working on it…");
      });
      if (mine !== running) return;
      if (keep) {
        const { id } = JSON.parse(await reply.text());
        await follow(id, mine);
        return;
      }
      await present(await unpack(reply), quiet);
      status(null, `Done in ${span(performance.now() - started)}`);
    } catch (failure) {
      if (mine !== running) return;
      failed(failure, quiet);
    } finally {
      if (mine === running) {
        if (output) output.classList.remove("stale");
        if (liveState) {
          liveState.textContent = live ? "Live" : "";
          liveState.classList.remove("busy");
        }
        if (!keep) busy(false);
      }
    }
  };

  const restoreForm = (args) => {
    for (const [name, value] of Object.entries(args || {})) {
      const node = field(name);
      if (!node || editors.has(node) || value === null || typeof value === "object") continue;
      const kind = node.dataset.kind;
      if (kind === "file" || kind === "files") continue;
      if (kind === "bool") node.checked = Boolean(value);
      else if (kind === "choice" && !node.matches("select")) {
        const option = [...node.querySelectorAll("input")].find((input) => input.value === String(value));
        if (option) option.checked = true;
      } else node.value = String(value);
      node.dispatchEvent(new Event("input", { bubbles: true }));
    }
  };

  const restoreFile = async (id, input) => {
    if (input.size > RESTORE_MAX) {
      const file = new File([], input.name, { type: input.type });
      Object.defineProperty(file, "size", { value: input.size });
      stored.set(file, { job: id, input: input.index, url: input.url, placeholder: true });
      return file;
    }
    const response = await fetch(input.url, { cache: "no-store" });
    if (!response.ok) return null;
    const file = new File([await response.blob()], input.name, { type: input.type });
    stored.set(file, { job: id, input: input.index, url: input.url });
    return file;
  };

  const restoreInputs = async (id, inputs) => {
    const grouped = new Map();
    await Promise.all(inputs.map(async (input) => {
      const picker = pickerNamed(input.field);
      if (!picker) return;
      const file = await restoreFile(id, input);
      if (!file) return;
      if (!grouped.has(picker)) grouped.set(picker, []);
      grouped.get(picker)[input.index] = file;
    }));
    for (const [picker, files] of grouped) picker.add(files.filter(Boolean));
  };

  const reopen = async (id) => {
    let info;
    try {
      info = await getJob(id);
    } catch (failure) {
      pointAt(null);
      status(null, failure.status === 404 ? "That job was deleted" : failure.message);
      return;
    }
    if (info.tool !== form.dataset.tool) return;
    showJob(id);
    restoreForm(info.form);
    const names = info.inputs.map((input) => input.name).join(", ").replace(/[<>&]/g, "");
    status(names ? `Reopened the job on <b>${names}</b>` : null, "Loading…");
    await restoreInputs(id, info.inputs).catch(() => null);
    if (info.state === "running") {
      await follow(id, ++running);
      return;
    }
    if (info.state === "done") {
      await present(fromJob(info), true);
      status(null, `Done in ${span(info.elapsed_ms)}`);
      return;
    }
    if (info.error) showError(info.error);
    status(null, info.state === "cancelled" ? "Stopped" : "Something went wrong");
  };
  const reopenId = new URLSearchParams(location.search).get("job");
  if (reopenId && !live) reopen(reopenId);

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (!run.disabled) execute(false);
  });
  addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      if (!run.disabled) execute(false);
    }
  });
  if (switcher) {
    switcher.addEventListener("click", async (event) => {
      const button = event.target.closest("[data-show]");
      if (!button || !stageApi) return;
      if (button.dataset.show === "result" && resultFile) {
        await stageApi.showResult(resultFile);
        showResultView(true);
      } else {
        await stageApi.showOriginal();
        showResultView(false);
      }
    });
  }
  if (live) {
    if (liveState) liveState.textContent = "Live";
    let timer;
    form.addEventListener("input", (event) => {
      if (event.target.closest("[data-error]")) return;
      clearTimeout(timer);
      timer = setTimeout(() => execute(true), 380);
    });
    form.addEventListener("change", () => {
      clearTimeout(timer);
      timer = setTimeout(() => execute(true), 380);
    });
    if (!form.querySelector("[data-main]")) execute(true);
  }
  if (mainText && !primary) mainText.focus();
}

document.addEventListener("input", (event) => {
  const swatch = event.target.closest("[data-swatch]");
  if (swatch) {
    const text = swatch.parentElement.querySelector("input[type=text]");
    text.value = swatch.value;
    text.dispatchEvent(new Event("input", { bubbles: true }));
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

async function asPng(blob) {
  if (blob.type === "image/png") return blob;
  const bitmap = await createImageBitmap(blob);
  const canvas = make("canvas", { width: bitmap.width, height: bitmap.height });
  canvas.getContext("2d").drawImage(bitmap, 0, 0);
  bitmap.close();
  return new Promise((resolve, reject) => canvas.toBlob((png) => (png ? resolve(png) : reject(new Error("The image could not be converted"))), "image/png"));
}

async function copyInBrowser(file) {
  if (file.kind === "text" && file.size <= TEXT_COPY_MAX) {
    await navigator.clipboard.writeText(await (await blobOf(file)).text());
    return `Copied the text of ${file.name}`;
  }
  if (file.kind === "image") {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blobOf(file).then(asPng) })]);
    return `Copied ${file.name} as an image`;
  }
  return null;
}

async function copyFiles(files) {
  const job = files[0] && files[0].job;
  if (job && files.every((file) => file.job === job)) await jobAction(job, "copy", { outputs: files.map((file) => file.index) });
  else {
    const parts = files.map((file) => ({ field: "file", file: new File([file.blob], file.name, { type: file.type }) }));
    await send("POST", "/copy", bundle({}, parts));
  }
  const what = files.length === 1 ? files[0].name : `${files.length} files`;
  return `Copied ${what}, paste into a folder, an email or a chat`;
}

async function copyToClipboard(file) {
  return (await copyInBrowser(file).catch(() => null)) || copyFiles([file]);
}

async function copyResult(button) {
  const file = results[Number(button.dataset.copyFile)];
  if (!file || button.disabled) return;
  button.disabled = true;
  button.textContent = "Copying\u2026";
  try {
    status(null, await copyToClipboard(file));
    button.textContent = "Copied";
    setTimeout(() => { button.textContent = "Copy"; button.disabled = false; }, 1400);
  } catch (failure) {
    button.textContent = "Copy";
    button.disabled = false;
    showError(failure.message);
  }
}

async function saveResult(button) {
  const file = results[Number(button.dataset.save)];
  if (!file || button.disabled) return;
  const label = button.textContent;
  button.disabled = true;
  button.textContent = "Saving\u2026";
  try {
    const reply = file.job
      ? (await jobAction(file.job, "save", { outputs: [file.index] })).saved[0]
      : JSON.parse(await (await send("POST", `/save?name=${encodeURIComponent(file.name)}`, file.blob)).text());
    const reveal = button.parentElement.querySelector("[data-reveal-file]");
    reveal.dataset.path = reply.path;
    reveal.title = reply.path;
    reveal.hidden = false;
    button.remove();
    status(null, `Saved ${reply.name} to Downloads`);
  } catch (failure) {
    button.disabled = false;
    button.textContent = label;
    showError(failure.message);
  }
}

function selectingText() {
  const active = document.activeElement;
  if (active && /^(input|textarea)$/i.test(active.tagName)) return active.selectionStart != null && active.selectionStart !== active.selectionEnd;
  return String(getSelection()).length > 0;
}

addEventListener("keydown", (event) => {
  if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey || !results.length) return;
  const key = event.key.toLowerCase();
  if (key === "s") {
    event.preventDefault();
    const pending = document.querySelectorAll("[data-save]");
    if (!pending.length) status(null, "Already saved to Downloads");
    for (const button of pending) saveResult(button);
  } else if (key === "c" && !selectingText()) {
    event.preventDefault();
    const buttons = document.querySelectorAll("[data-copy-file]");
    if (buttons.length === 1) copyResult(buttons[0]);
    else copyFiles(results).then((message) => status(null, message), (failure) => showError(failure.message));
  }
});

async function openViewer(file) {
  const template = document.getElementById("viewer");
  if (!template) return;
  const dialog = document.createElement("dialog");
  dialog.className = "viewer";
  dialog.append(template.content.cloneNode(true));
  dialog.querySelector("[data-slot=name]").textContent = file.name;
  dialog.querySelector("[data-slot=size]").textContent = bytes(file.size);
  const link = dialog.querySelector("[data-slot=download]");
  link.href = file.url;
  link.download = file.name;
  const body = dialog.querySelector("[data-slot=body]");
  body.classList.add(file.kind);
  dialog.addEventListener("close", () => dialog.remove());
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog || event.target.closest("[data-close]")) dialog.close();
  });
  document.body.append(dialog);
  dialog.showModal();
  let content;
  if (file.kind === "image") content = make("img", { src: file.url, alt: file.name });
  else if (file.kind === "rendered") content = make("img", { src: file.preview || "", alt: file.name });
  else if (file.kind === "pdf") content = make("iframe", { src: file.url, title: file.name });
  else if (file.kind === "video" || file.kind === "audio") content = make(file.kind, { src: file.url, controls: true });
  else if (file.kind === "text") {
    content = make("pre", { className: "viewer-text" });
    const text = await textOf(file, TEXT_PREVIEW).catch((failure) => failure.message);
    content.textContent = file.size > TEXT_PREVIEW ? `${text}\n… showing the first 512 KB of ${bytes(file.size)}` : text;
  } else content = make("p", { className: "empty", textContent: "There is no preview for this kind of file." });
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
  const copyFile = event.target.closest("[data-copy-file]");
  if (copyFile) {
    copyResult(copyFile);
    return;
  }
  const save = event.target.closest("[data-save]");
  if (save) {
    saveResult(save);
    return;
  }
  const revealFile = event.target.closest("[data-reveal-file]");
  if (revealFile) {
    send("POST", "/reveal", JSON.stringify({ path: revealFile.dataset.path })).catch((failure) => showError(failure.message));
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
    const label = copy.textContent;
    copy.textContent = "Copied";
    setTimeout(() => { copy.textContent = label; }, 1400);
  }
});

const jobsMain = document.querySelector("[data-jobs-page], [data-job-page]") ? main : null;

async function loadJobResults() {
  const box = document.querySelector("[data-job-result]");
  if (!box) return;
  const info = await getJob(box.dataset.jobResult).catch(() => null);
  if (info) results = fromJob(info).files;
}

async function refreshJobs() {
  if (!jobsMain) return;
  const response = await fetch(location.href, { cache: "no-store", headers: { "X-Fragment": "1" } }).catch(() => null);
  if (!response) return;
  if (response.status === 404) {
    location.href = "/jobs";
    return;
  }
  if (!response.ok) return;
  const html = await response.text();
  const scroll = main.scrollTop;
  const focused = document.activeElement && document.activeElement.name === "q" ? document.activeElement : null;
  if (focused) return;
  main.innerHTML = html;
  main.scrollTop = scroll;
  await loadJobResults();
  refreshRunning();
}

function pollJobs() {
  if (!jobsMain) return;
  setTimeout(async () => {
    if (!document.hidden && main.querySelector("[data-poll]")) await refreshJobs();
    pollJobs();
  }, 1000);
}

if (jobsMain) {
  loadJobResults();
  pollJobs();
}

document.addEventListener("error", (event) => {
  const image = event.target;
  if (!(image instanceof HTMLImageElement) || !image.closest(".job-thumb, .out .thumb")) return;
  const name = image.closest(".out") ? (image.closest(".out").querySelector(".meta strong") || {}).textContent || "" : "";
  image.replaceWith(make("span", { className: "broken", textContent: extension(name) }));
}, true);

async function jobsRequest(work) {
  try {
    await work();
    await refreshJobs();
  } catch (failure) {
    alert(failure.message);
  }
}

document.addEventListener("click", (event) => {
  const pin = event.target.closest("[data-job-pin]");
  if (pin) {
    event.preventDefault();
    jobsRequest(() => jobAction(pin.dataset.jobPin, "pin", { pinned: pin.getAttribute("aria-pressed") !== "true" }));
    return;
  }
  const reveal = event.target.closest("[data-job-reveal]");
  if (reveal) {
    event.preventDefault();
    const body = {};
    if (reveal.dataset.input != null) body.input = Number(reveal.dataset.input);
    if (reveal.dataset.output != null) body.output = Number(reveal.dataset.output);
    jobAction(reveal.dataset.jobReveal, "reveal", body).catch((failure) => alert(failure.message));
    return;
  }
  const stop = event.target.closest("[data-job-cancel]");
  if (stop) {
    event.preventDefault();
    stop.disabled = true;
    jobsRequest(() => jobAction(stop.dataset.jobCancel, "cancel"));
    return;
  }
  const remove = event.target.closest("[data-job-delete]");
  if (remove) {
    event.preventDefault();
    if (!confirm("Delete this job and every file it keeps?")) return;
    jobsRequest(async () => {
      await send("DELETE", `/api/jobs/${encodeURIComponent(remove.dataset.jobDelete)}`);
      if (remove.dataset.then) location.href = remove.dataset.then;
    });
    return;
  }
  const clear = event.target.closest("[data-clear]");
  if (clear) {
    if (!confirm("Delete every job that is not pinned or running?")) return;
    jobsRequest(() => send("POST", "/api/jobs/clear", JSON.stringify({ scope: clear.dataset.clear })));
    return;
  }
  const clean = event.target.closest("[data-clean]");
  if (clean) {
    clean.disabled = true;
    jobsRequest(async () => {
      const reply = JSON.parse(await (await send("POST", "/api/jobs/clean", "{}")).text());
      clean.textContent = reply.removed ? `Removed ${reply.removed}, freed ${bytes(reply.freed)}` : "Nothing to clean";
    });
    return;
  }
  const storeReveal = event.target.closest("[data-store-reveal]");
  if (storeReveal) send("POST", "/api/jobs/reveal", "{}").catch((failure) => alert(failure.message));
});

document.addEventListener("change", (event) => {
  const select = event.target.closest("[data-retention] select");
  if (!select) return;
  const body = { [select.name]: Number(select.value) };
  jobsRequest(() => send("POST", "/api/settings", JSON.stringify(body)));
});
