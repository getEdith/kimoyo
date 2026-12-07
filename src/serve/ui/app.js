const root = document.documentElement;
const search = document.getElementById("q");
const app = document.getElementById("app");
const form = document.querySelector("form.run");
const pickers = new Map();
const attachments = new Map();
const editors = new Map();
const THEMES = ["system", "light", "dark"];
const NATIVE_IMAGES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif", "image/bmp", "image/svg+xml", "image/x-icon", "image/vnd.microsoft.icon"]);
const TEXT_TYPES = /^(text\/|application\/(json|xml|x-yaml|yaml|toml|javascript|x-subrip|ld\+json))/;
const TEXT_PREVIEW = 512 * 1024;
const SVG = "http://www.w3.org/2000/svg";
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

function round(value) {
  return Math.round(value * 10) / 10;
}

function kindOf(type, name) {
  if (type === "application/pdf") return "pdf";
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

function framedHead(blob) {
  return blob.slice(0, 4).arrayBuffer().then(async (buffer) => {
    const length = new DataView(buffer).getUint32(0);
    return { head: JSON.parse(await blob.slice(4, 4 + length).text()), base: 4 + length };
  });
}

function post(url, body, onProgress) {
  return new Promise((resolve, reject) => {
    const request = new XMLHttpRequest();
    request.open("POST", url);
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
      let message = `Request failed (${request.status})`;
      try { message = JSON.parse(await request.response.text()).error || message; } catch { message = `Request failed (${request.status})`; }
      reject(new Error(message));
    };
    request.onerror = () => reject(new Error("The server could not be reached"));
    request.send(body);
  });
}

function bundle(args, files) {
  const manifest = new TextEncoder().encode(JSON.stringify({
    args,
    files: files.map(({ field, file }) => ({ field, name: file.name, size: file.size })),
  }));
  const length = new Uint8Array(4);
  new DataView(length.buffer).setUint32(0, manifest.length);
  return new Blob([length, manifest, ...files.map(({ file }) => file)]);
}

function announceFiles(name) {
  document.dispatchEvent(new CustomEvent("files-changed", { detail: { name } }));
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
    announceFiles(box.dataset.name);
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
        if (kind === "image") badge.replaceWith(make("img", { className: "mini", alt: "", src: item.url }));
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
      const form = box.dataset.form;
      if (form !== "object") return { value: pairs.map(([key, value]) => `${key}${form}${value}`), files: [] };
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
    row.querySelector("[data-remove-color]").addEventListener("click", () => row.remove());
    list.append(row);
  };
  box.querySelector("[data-add-color]").addEventListener("click", () => add("#22c55e"));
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
    const value = text.trim();
    if (!value) return;
    const chip = make("li", {}, make("span", { textContent: value }),
      make("button", { type: "button", className: "x", ariaLabel: `Remove ${value}`, textContent: "×", onclick: () => chip.remove() }));
    chip.dataset.value = value;
    list.append(chip);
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
    const picker = [...pickers.values()].find((candidate) => candidate.zone.closest(".picker.primary"));
    const file = picker && picker.files()[0];
    holder.replaceChildren();
    fields = [];
    if (!file) {
      empty.hidden = false;
      empty.textContent = "Choose a PDF form above and its fields appear here to fill in.";
      return;
    }
    const mine = ++token;
    empty.hidden = false;
    empty.textContent = "Reading the form…";
    try {
      const primaryName = form.querySelector(".picker.primary").dataset.name;
      const blob = await post(`/run/${encodeURIComponent(form.dataset.tool)}`, bundle({}, [{ field: primaryName, file }]));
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
    const primary = form.querySelector(".picker.primary");
    if (primary && event.detail.name === primary.dataset.name) load();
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
  const canvasKind = box.dataset.canvas;
  const list = box.querySelector(".rows");
  const pagesBox = box.querySelector(".pages");
  const emptyCanvas = box.querySelector(".canvas-empty");
  const variants = [...box.querySelectorAll("template[data-variant]")].map((node) => ({
    index: Number(node.dataset.variant),
    value: node.dataset.value,
    mark: node.dataset.mark,
    label: node.dataset.label,
    node,
  }));
  const buttons = [...box.querySelectorAll("[data-add]")];
  let pages = [];
  let tool = null;
  let selected = null;

  const setTool = (variant) => {
    tool = variant;
    for (const button of buttons) {
      if (button.classList.contains("placed")) button.setAttribute("aria-pressed", String(variants[Number(button.dataset.add)] === tool));
    }
    box.classList.toggle("drawing", Boolean(tool));
  };

  const coordsOf = (row) => {
    const values = {};
    for (const input of row.querySelectorAll("[data-coord]")) values[input.dataset.coord] = input.value === "" ? null : Number(input.value);
    return values;
  };

  const pageOf = (row) => {
    const input = row.querySelector("[data-sub=page]");
    if (!input) return canvasKind === "image" ? 1 : null;
    return /^\d+$/.test(input.value.trim()) ? Number(input.value.trim()) : null;
  };

  const describe = (row) => {
    const variant = variants[Number(row.dataset.variant)];
    const page = pageOf(row);
    const where = row.querySelector(".row-where");
    const c = coordsOf(row);
    const parts = [];
    if (page && canvasKind === "pdf") parts.push(`page ${page}`);
    if (variant.mark === "point" && c.x != null) parts.push(`at ${round(c.x)}, ${round(c.y)}`);
    if ((variant.mark === "area" || variant.mark === "rects") && c.width != null) parts.push(`${round(c.width)} × ${round(c.height)}`);
    where.textContent = parts.join(" · ");
  };

  const draw = () => {
    for (const page of pages) page.svg.replaceChildren();
    [...list.children].forEach((row, index) => {
      describe(row);
      const variant = variants[Number(row.dataset.variant)];
      const page = pages[(pageOf(row) || 0) - 1];
      if (!page || variant.mark === "none") return;
      const c = coordsOf(row);
      const color = (row.querySelector("[data-sub=color]") || {}).value || (row.querySelector("[data-sub=fill]") || {}).value || "";
      const group = document.createElementNS(SVG, "g");
      group.dataset.row = index;
      group.setAttribute("class", `mark v-${variant.value}${row === selected ? " selected" : ""}`);
      if (color) group.style.setProperty("--mark", color);
      if ((variant.mark === "area" || variant.mark === "rects") && c.width != null) {
        const rect = document.createElementNS(SVG, "rect");
        for (const [attr, value] of [["x", c.x], ["y", c.y], ["width", c.width], ["height", c.height]]) rect.setAttribute(attr, value);
        group.append(rect);
      } else if (variant.mark === "point" && c.x != null) {
        const dot = document.createElementNS(SVG, "circle");
        dot.setAttribute("cx", c.x);
        dot.setAttribute("cy", c.y);
        dot.setAttribute("r", page.width / 140);
        group.append(dot);
        const text = (row.querySelector("[data-sub=text]") || {}).value;
        if (text) {
          const label = document.createElementNS(SVG, "text");
          label.setAttribute("x", c.x + page.width / 90);
          label.setAttribute("y", c.y + page.width / 200);
          label.setAttribute("font-size", Number((row.querySelector("[data-sub=font_size]") || {}).value) || 12);
          label.textContent = text.split("\n")[0].slice(0, 60);
          group.append(label);
        }
      } else if (variant.mark === "line" && c.x1 != null) {
        const line = document.createElementNS(SVG, "line");
        for (const attr of ["x1", "y1", "x2", "y2"]) line.setAttribute(attr, c[attr]);
        group.append(line);
      } else if (variant.mark === "ink" && row.dataset.paths) {
        for (const path of JSON.parse(row.dataset.paths)) {
          const line = document.createElementNS(SVG, "polyline");
          line.setAttribute("points", path.map((point) => point.join(",")).join(" "));
          group.append(line);
        }
      }
      page.svg.append(group);
    });
  };

  const select = (row) => {
    selected = row;
    for (const other of list.children) other.classList.toggle("selected", other === row);
    draw();
  };

  const addRow = (variant, place = {}) => {
    const row = variant.node.content.firstElementChild.cloneNode(true);
    row.dataset.variant = variant.index;
    const pageInput = row.querySelector("[data-sub=page]");
    if (pageInput && place.page) pageInput.value = String(place.page);
    for (const [coord, value] of Object.entries(place.coords || {})) {
      const input = row.querySelector(`[data-coord="${coord}"]`);
      if (input) input.value = round(value);
    }
    if (place.paths) {
      row.dataset.paths = JSON.stringify(place.paths);
      const info = row.querySelector("[data-ink]");
      if (info) info.textContent = `Drawn on page ${place.page || 1}`;
    }
    for (const swatch of row.querySelectorAll("[data-swatch]")) swatch.value = "#000000";
    setupSubFiles(row);
    list.append(row);
    select(row);
    const first = row.querySelector(".subs [data-sub]:not([data-sub=page])");
    if (first && first.tagName !== "SPAN" && place.focus !== false) first.focus({ preventScroll: true });
    row.scrollIntoView({ block: "nearest", behavior: "smooth" });
    return row;
  };

  list.addEventListener("click", (event) => {
    const row = event.target.closest(".row");
    if (!row) return;
    if (event.target.closest("[data-remove]")) {
      if (selected === row) selected = null;
      row.remove();
      draw();
      return;
    }
    const move = event.target.closest("[data-move]");
    if (move) {
      const sibling = Number(move.dataset.move) < 0 ? row.previousElementSibling : row.nextElementSibling;
      if (sibling) {
        if (Number(move.dataset.move) < 0) sibling.before(row);
        else sibling.after(row);
      }
      draw();
      return;
    }
    if (row !== selected) select(row);
  });
  list.addEventListener("input", draw);
  list.addEventListener("focusin", (event) => {
    const row = event.target.closest(".row");
    if (row && row !== selected) select(row);
  });

  for (const button of buttons) {
    button.addEventListener("click", () => {
      const variant = variants[Number(button.dataset.add)];
      if (button.classList.contains("placed")) {
        if (!pages.length) {
          addRow(variant, { page: 1 });
          return;
        }
        setTool(tool === variant ? null : variant);
      } else addRow(variant, { page: 1 });
    });
  }
  const firstPlaced = variants.find((variant) => buttons[variant.index].classList.contains("placed"));

  const point = (svg, page, event) => {
    const rect = svg.getBoundingClientRect();
    return [
      Math.min(Math.max((event.clientX - rect.left) / rect.width * page.width, 0), page.width),
      Math.min(Math.max((event.clientY - rect.top) / rect.height * page.height, 0), page.height),
    ];
  };

  const attach = (page, number) => {
    const svg = page.svg;
    let start = null;
    let ghost = null;
    let ink = null;
    svg.addEventListener("pointerdown", (event) => {
      const hit = event.target.closest("g.mark");
      if (!tool) {
        if (hit) select(list.children[Number(hit.dataset.row)]);
        return;
      }
      event.preventDefault();
      svg.setPointerCapture(event.pointerId);
      start = point(svg, page, event);
      if (tool.mark === "area" || tool.mark === "rects") {
        ghost = document.createElementNS(SVG, "rect");
      } else if (tool.mark === "line") {
        ghost = document.createElementNS(SVG, "line");
      } else if (tool.mark === "ink") {
        ink = [start];
        ghost = document.createElementNS(SVG, "polyline");
      }
      if (ghost) {
        ghost.setAttribute("class", "ghost");
        svg.append(ghost);
      }
    });
    svg.addEventListener("pointermove", (event) => {
      if (!start || !ghost) return;
      const [x, y] = point(svg, page, event);
      if (tool.mark === "area" || tool.mark === "rects") {
        ghost.setAttribute("x", Math.min(x, start[0]));
        ghost.setAttribute("y", Math.min(y, start[1]));
        ghost.setAttribute("width", Math.abs(x - start[0]));
        ghost.setAttribute("height", Math.abs(y - start[1]));
      } else if (tool.mark === "line") {
        ghost.setAttribute("x1", start[0]);
        ghost.setAttribute("y1", start[1]);
        ghost.setAttribute("x2", x);
        ghost.setAttribute("y2", y);
      } else if (tool.mark === "ink") {
        ink.push([round(x), round(y)]);
        ghost.setAttribute("points", ink.map((p) => p.join(",")).join(" "));
      }
    });
    svg.addEventListener("pointerup", (event) => {
      if (!start) return;
      const [x, y] = point(svg, page, event);
      const from = start;
      start = null;
      if (ghost) ghost.remove();
      ghost = null;
      const small = page.width / 60;
      if (tool.mark === "point") {
        addRow(tool, { page: number, coords: { x, y } });
      } else if (tool.mark === "area" || tool.mark === "rects") {
        let width = Math.abs(x - from[0]);
        let height = Math.abs(y - from[1]);
        let left = Math.min(x, from[0]);
        let top = Math.min(y, from[1]);
        if (width < small && height < small) {
          width = page.width / 4;
          height = page.width / 10;
          left = Math.min(from[0], page.width - width);
          top = Math.min(from[1], page.height - height);
        }
        addRow(tool, { page: number, coords: { x: left, y: top, width, height } });
      } else if (tool.mark === "line") {
        if (Math.hypot(x - from[0], y - from[1]) < small) return;
        addRow(tool, { page: number, coords: { x1: from[0], y1: from[1], x2: x, y2: y } });
      } else if (tool.mark === "ink") {
        if (ink && ink.length > 1) addRow(tool, { page: number, paths: [ink], focus: false });
        ink = null;
      }
    });
  };

  const show = (loaded, note) => {
    pages = loaded;
    pagesBox.replaceChildren(...pages.map((page, index) => {
      const svg = document.createElementNS(SVG, "svg");
      svg.setAttribute("viewBox", `0 0 ${page.width} ${page.height}`);
      svg.setAttribute("preserveAspectRatio", "none");
      svg.setAttribute("class", "layer");
      page.svg = svg;
      attach(page, index + 1);
      const sheet = make("div", { className: "sheet" }, make("img", { src: page.url, alt: `Page ${index + 1}`, draggable: false }), svg);
      sheet.style.aspectRatio = `${page.width} / ${page.height}`;
      return make("figure", { className: "page" }, sheet, canvasKind === "pdf" ? make("figcaption", { textContent: `Page ${index + 1}` }) : null);
    }));
    emptyCanvas.hidden = pages.length > 0 && !note;
    emptyCanvas.textContent = note || emptyCanvas.textContent;
    if (pages.length && !tool && firstPlaced) setTool(firstPlaced);
    draw();
  };

  let token = 0;
  const load = async () => {
    const primary = form.querySelector(".picker.primary");
    const picker = primary && pickers.get(primary);
    const file = picker && picker.files()[0];
    for (const page of pages) URL.revokeObjectURL(page.url);
    const mine = ++token;
    if (!file) {
      emptyCanvas.textContent = canvasKind === "pdf" ? "Choose a PDF above and its pages appear here." : "Choose an image above and it appears here.";
      show([]);
      return;
    }
    if (canvasKind === "image") {
      const url = URL.createObjectURL(file);
      const image = new Image();
      image.onload = () => {
        if (mine === token) show([{ width: image.naturalWidth, height: image.naturalHeight, url }]);
      };
      image.onerror = () => {
        if (mine === token) show([], "This image cannot be shown in the browser. Enter each area as numbers below.");
      };
      image.src = url;
      return;
    }
    emptyCanvas.hidden = false;
    emptyCanvas.textContent = "Loading pages…";
    try {
      const blob = await post("/pages", file);
      if (mine !== token) return;
      const { head, base } = await framedHead(blob);
      const loaded = head.pages.map((page) => ({
        width: page.width,
        height: page.height,
        url: URL.createObjectURL(blob.slice(base + page.offset, base + page.offset + page.size, "image/jpeg")),
      }));
      show(loaded, head.count > loaded.length ? `Showing the first ${loaded.length} of ${head.count} pages; type a page number below for the rest.` : "");
    } catch (failure) {
      if (mine === token) show([], `${failure.message}. You can still add changes and type their positions below.`);
    }
  };
  if (canvasKind !== "none") {
    document.addEventListener("files-changed", (event) => {
      const primary = form.querySelector(".picker.primary");
      if (primary && event.detail.name === primary.dataset.name) load();
    });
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
        const c = coordsOf(row);
        const missing = Object.values(c).some((number) => number == null);
        if (missing) throw new Error(`${where}: place it on the page or fill in its position`);
        if (variant.mark === "rects") object.rects = [[c.x, c.y, c.width, c.height]];
        else Object.assign(object, c);
        if (variant.mark === "ink") object.paths = JSON.parse(row.dataset.paths || "[]");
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

const primaryBox = form && form.querySelector(".picker.primary");
const primary = primaryBox ? setupPicker(primaryBox) : null;
if (form) for (const box of form.querySelectorAll(".picker:not(.primary)")) setupPicker(box);
const attachSetters = new Map();
if (form) for (const box of form.querySelectorAll("[data-attach]")) attachSetters.set(box, setupAttach(box));
if (form) {
  for (const box of form.querySelectorAll(".editor[data-kind]")) {
    const setup = SETUP[box.dataset.kind];
    if (setup) editors.set(box, setup(box));
  }
  setupSubFiles(form);
}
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
  const error = form.querySelector(".error");
  const result = document.querySelector(".result");
  const pending = document.getElementById("pending");
  let running = false;
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (running) return;
    error.textContent = "";
    let parts;
    try {
      parts = collect();
    } catch (failure) {
      error.textContent = failure.message;
      return;
    }
    running = true;
    run.style.minWidth = `${run.offsetWidth}px`;
    run.disabled = true;
    run.classList.add("busy");
    release();
    const card = pending.content.firstElementChild.cloneNode(true);
    const status = card.querySelector("[data-status]");
    const bar = card.querySelector("[data-progress]");
    result.style.minHeight = `${result.offsetHeight}px`;
    result.replaceChildren(card);
    const box = card.getBoundingClientRect();
    if (box.bottom > innerHeight) card.scrollIntoView({ block: "nearest", behavior: "smooth" });
    const total = parts.files.reduce((sum, { file }) => sum + file.size, 0);
    try {
      const blob = await post(`/run/${encodeURIComponent(form.dataset.tool)}`, bundle(parts.args, parts.files), (share) => {
        if (total > 1024 * 1024 && share < 1) {
          status.textContent = `Sending files, ${Math.round(share * 100)}%`;
          bar.style.width = `${share * 100}%`;
        } else {
          status.textContent = "Working on it";
          bar.parentElement.classList.add("indeterminate");
        }
      });
      const { html, files } = await unpack(blob);
      results = files;
      result.innerHTML = html;
      hydrate(result);
    } catch (failure) {
      result.replaceChildren();
      error.textContent = failure.message;
    } finally {
      result.style.minHeight = "";
      running = false;
      run.disabled = false;
      run.classList.remove("busy");
      run.style.minWidth = "";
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
  if (file.kind === "image") content = make("img", { src: file.url, alt: file.name });
  else if (file.kind === "rendered") content = make("img", { src: file.preview || "", alt: file.name });
  else if (file.kind === "pdf") content = make("iframe", { src: file.url, title: file.name });
  else if (file.kind === "video" || file.kind === "audio") content = make(file.kind, { src: file.url, controls: true });
  else if (file.kind === "text") {
    content = make("pre", { className: "viewer-text" });
    const text = await file.blob.slice(0, TEXT_PREVIEW).text();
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
    return;
  }
  if (event.target.closest("[data-edit]")) {
    document.querySelector(".result").replaceChildren();
    release();
    form.scrollIntoView({ behavior: "smooth", block: "start" });
  }
});
