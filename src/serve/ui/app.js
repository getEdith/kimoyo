const app = document.getElementById("app");
const search = document.getElementById("q");
const state = { category: "all" };
let catalogRequest;
let dropTarget = null;
let pasteTarget = null;

const ICONS = {
  image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="m3 17 5-5 4 4 3-3 6 6"/>',
  pdf: '<path d="M6 2h8l5 5v15H6z"/><path d="M14 2v5h5M9 13h6M9 17h4"/>',
  media: '<path d="M4 10v4M8 6v12M12 3v18M16 7v10M20 10v4"/>',
  data: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M3 15h18M9 4v16"/>',
  developer: '<path d="m8 7-5 5 5 5M16 7l5 5-5 5M13.5 5l-3 14"/>',
  text: '<path d="M4 6h16M4 11h16M4 16h10M4 21h6"/>',
  design: '<circle cx="12" cy="12" r="9"/><circle cx="8" cy="10" r="1.2"/><circle cx="12" cy="7.5" r="1.2"/><circle cx="16" cy="10" r="1.2"/><path d="M12 21a2.5 2.5 0 0 1 0-5h2a3 3 0 0 0 3-3"/>',
  files: '<path d="M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>',
  security: '<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
  business: '<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M9 7V4h6v3M3 13h18"/>',
  social: '<path d="M4 5h16v11H9l-5 4z"/>',
  utilities: '<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 7h8M8 12h.01M12 12h.01M16 12h.01M8 16h.01M12 16h.01M16 16h.01"/>',
};
const HUES = {
  image: "#e5484d", pdf: "#e54d2e", media: "#8e4ec6", data: "#0090ff", developer: "#30a46c", text: "#6e56cf",
  design: "#d6409f", files: "#f76b15", security: "#12a594", business: "#3e63dd", social: "#00a2c7", utilities: "#ad7f58",
};
const UPPER = new Set("pdf png jpg jpeg svg csv tsv json yaml toml xml sql url urls uuid ulid jwt qr html css js md5 sha sha1 sha256 gif webp mp3 mp4 wav flac ogg aac heic heif avif ico icns tiff bmp exif ocr api ip ipv4 ipv6 dns totp otp pem ssh rsa utf8 ascii hex rgb hsl cmyk lufs ics vcf epub docx pptx xlsx ini env http cidr iban bmi gst vat emi roi npv irr tar gz zip xz zst bz2 md rtf srt vtt mov mkv webm opus m4a aiff dds exr hdr qoi tga pnm av1 h264 hevc vp9 prores cbor bson ean upc isbn crc hmac aes bcrypt gps id css3 latex".split(" "));

function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props || {})) {
    if (value == null || value === false) continue;
    if (key.startsWith("on")) el.addEventListener(key.slice(2), value);
    else if (key === "class") el.className = value;
    else if (key === "value" || key === "checked") el[key] = value;
    else el.setAttribute(key, value === true ? "" : value);
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid != null && kid !== false) el.append(kid instanceof Node ? kid : String(kid));
  }
  return el;
}

function icon(category, large) {
  const box = h("span", { class: large ? "icon lg" : "icon", "aria-hidden": "true" });
  box.style.setProperty("--hue", HUES[category] || "#888");
  box.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[category] || ICONS.utilities}</svg>`;
  return box;
}

function title(name) {
  return name.split("-").map((word, index) => {
    if (UPPER.has(word)) return word.toUpperCase();
    return index === 0 ? word.charAt(0).toUpperCase() + word.slice(1) : word;
  }).join(" ");
}

function label(name) {
  const text = name.replace(/_/g, " ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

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

function duration(ms) {
  if (ms < 1000) return `${ms < 10 ? ms.toFixed(1) : Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(2)} s`;
}

function extension(name) {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1, dot + 6) : "file";
}

function catalog() {
  catalogRequest ??= fetch("/api/tools").then((response) => response.json());
  return catalogRequest;
}

async function api(path, body) {
  const response = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Kimoyo": "1" },
    body: JSON.stringify(body),
  });
  const data = await response.json().catch(() => ({ error: response.statusText }));
  if (!response.ok) throw new Error(data.error || `Request failed (${response.status})`);
  return data;
}

function go(path) {
  if (path !== location.pathname) history.pushState(null, "", path);
  render();
  window.scrollTo(0, 0);
}

document.addEventListener("click", (event) => {
  const link = event.target.closest("a[data-nav]");
  if (!link || event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
  event.preventDefault();
  if (link.getAttribute("href") === "/") search.value = "";
  go(link.getAttribute("href"));
});
addEventListener("popstate", render);
addEventListener("keydown", (event) => {
  if (event.key === "/" && !/^(input|textarea|select)$/i.test(document.activeElement.tagName)) {
    event.preventDefault();
    search.focus();
  }
});

let searchTimer;
search.addEventListener("input", () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    if (location.pathname !== "/") history.pushState(null, "", "/");
    render();
  }, 120);
});

addEventListener("dragover", (event) => {
  if (!dropTarget) return;
  event.preventDefault();
  dropTarget.zone.classList.add("over");
});
addEventListener("dragleave", (event) => {
  if (dropTarget && !event.relatedTarget) dropTarget.zone.classList.remove("over");
});
addEventListener("drop", (event) => {
  if (!dropTarget) return;
  event.preventDefault();
  dropTarget.zone.classList.remove("over");
  if (event.dataTransfer.files.length) dropTarget.add(event.dataTransfer.files);
});

addEventListener("paste", (event) => {
  const files = Array.from(event.clipboardData.files).map((file) => {
    if (!/^image\.\w+$/.test(file.name)) return file;
    const now = new Date();
    const pad = (value) => String(value).padStart(2, "0");
    const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
    return new File([file], `pasted-${stamp}.${file.name.split(".").pop()}`, { type: file.type });
  });
  if (files.length && dropTarget) {
    event.preventDefault();
    dropTarget.add(files);
    return;
  }
  if (!pasteTarget || /^(input|textarea|select)$/i.test(document.activeElement.tagName)) return;
  const text = event.clipboardData.getData("text");
  if (!text) return;
  event.preventDefault();
  pasteTarget.value = text;
  pasteTarget.focus();
});

async function render() {
  dropTarget = null;
  pasteTarget = null;
  const path = decodeURIComponent(location.pathname.slice(1));
  document.querySelector(".links a").toggleAttribute("aria-current", path === "api");
  if (!path) return home();
  if (path === "api") return apiPage();
  return toolPage(path);
}

function card(tool, category) {
  return h("a", { class: "card", href: `/${tool.name}`, "data-nav": true },
    icon(category),
    h("strong", null, title(tool.name)),
    h("p", null, tool.summary));
}

async function home() {
  document.title = "Kimoyo";
  const data = await catalog();
  const query = search.value.trim();
  const categoryOf = new Map(data.tools.map((tool) => [tool.name, tool.category]));
  if (query) {
    const found = await fetch(`/api/search?q=${encodeURIComponent(query)}`).then((response) => response.json());
    if (search.value.trim() !== query) return;
    app.replaceChildren(
      h("section", { class: "hero" }, h("h1", null, `Results for “${query}”`)),
      found.note ? h("p", { class: "note" }, found.note) : null,
      found.tools.length
        ? h("div", { class: "grid" }, found.tools.map((tool) => card(tool, tool.category || categoryOf.get(tool.name))))
        : h("p", { class: "empty" }, "No tools matched. Try fewer or different words."),
    );
    return;
  }
  const counts = {};
  for (const tool of data.tools) counts[tool.category] = (counts[tool.category] || 0) + 1;
  const grid = h("div");
  const chips = h("div", { class: "chips", role: "group", "aria-label": "Categories" });
  const chip = (slug, text, count) => h("button", {
    class: "chip", type: "button", "aria-pressed": String(state.category === slug),
    onclick: (event) => {
      state.category = slug;
      for (const other of chips.children) other.setAttribute("aria-pressed", String(other === event.currentTarget));
      fill();
    },
  }, text, h("span", null, count));
  chips.append(chip("all", "All", data.tools.length), ...data.categories.filter((c) => counts[c.slug]).map((c) => chip(c.slug, c.label, counts[c.slug])));
  function fill() {
    const groups = data.categories.filter((c) => state.category === "all" || state.category === c.slug);
    grid.replaceChildren(...groups.map((group) => {
      const tools = data.tools.filter((tool) => tool.category === group.slug);
      if (!tools.length) return null;
      return h("section", { class: "group" },
        h("h2", null, group.label),
        h("div", { class: "grid" }, tools.map((tool) => card(tool, tool.category))));
    }).filter(Boolean));
  }
  fill();
  app.replaceChildren(
    h("section", { class: "hero" },
      h("h1", null, "Every tool you need, on your computer"),
      h("p", null, `${data.tools.length} tools for images, PDFs, audio, video, data and text. Nothing is uploaded anywhere.`)),
    chips,
    grid,
  );
}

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

function picker(field, primary, onChange) {
  const multiple = field.kind === "files";
  const items = [];
  const input = h("input", { type: "file", hidden: true, multiple });
  const list = h("ul", { class: "files" });
  const noun = multiple ? "files" : "file";
  const choose = h("button", { type: "button", class: primary ? "btn cta xl" : "btn", onclick: () => input.click() },
    primary ? `Select ${noun}` : `Choose ${noun}`);
  const more = h("button", { type: "button", class: "btn ghost add", onclick: () => input.click() }, multiple ? "+ Add more" : "Replace");
  const hint = h("small", null, primary ? `or drop or paste ${noun} here` : field.help);
  const zone = h("div", { class: primary ? "drop" : "drop mini" });
  function refresh() {
    zone.classList.toggle("has", items.length > 0);
    zone.replaceChildren(...(items.length ? [list, more] : [choose, hint]));
    onChange();
  }
  function remove(item) {
    items.splice(items.indexOf(item), 1);
    item.row.remove();
    refresh();
  }
  function add(files) {
    for (const file of Array.from(files)) {
      if (!multiple) for (const old of items.splice(0)) old.row.remove();
      const progress = h("span", { class: "progress" });
      const item = { row: null, promise: null };
      const badge = h("span", { class: "ext" }, extension(file.name));
      const nameButton = h("button", { type: "button", class: "name", title: `Preview ${file.name}`, disabled: true }, file.name);
      item.row = h("li", null,
        badge,
        nameButton,
        h("span", { class: "size" }, bytes(file.size)),
        h("button", { type: "button", class: "x", "aria-label": `Remove ${file.name}`, onclick: () => remove(item) }, "×"),
        progress);
      const sent = upload(file, (share) => { progress.style.width = `${share * 100}%`; });
      item.promise = sent.then((body) => body.path);
      sent.then((body) => {
        item.row.classList.add("done");
        if (body.preview) badge.replaceWith(h("img", { class: "mini", src: body.preview, alt: "" }));
        if (previewKind(body)) {
          nameButton.disabled = false;
          nameButton.addEventListener("click", () => openViewer(body));
        }
      }, () => item.row.classList.add("failed"));
      items.push(item);
      list.append(item.row);
      if (!multiple) break;
    }
    refresh();
  }
  input.addEventListener("change", () => {
    add(input.files);
    input.value = "";
  });
  refresh();
  return {
    el: h("div", { class: "picker" }, input, zone),
    zone,
    add,
    count: () => items.length,
    async value() {
      if (!items.length) return undefined;
      const paths = await Promise.all(items.map((item) => item.promise));
      return multiple ? paths : paths[0];
    },
  };
}

function control(field, onChange) {
  const id = `f-${field.name}`;
  const wrap = (input, hint = field.help) => h("div", { class: "field" },
    h("label", { for: id }, label(field.name)), input, hint ? h("small", null, hint) : null);
  const blank = (value) => (value === "" ? undefined : value);
  switch (field.kind) {
    case "bool": {
      const on = field.default === "true";
      const input = h("input", { type: "checkbox", class: "switch", id, checked: on });
      return {
        el: h("label", { class: "field toggle", for: id },
          h("span", null, h("span", { class: "label" }, label(field.name)), h("small", null, field.help)), input),
        get: () => (input.checked === on ? undefined : input.checked),
      };
    }
    case "int":
    case "float": {
      const input = h("input", {
        type: "number", id, value: field.default ?? "", step: field.kind === "int" ? "1" : "any",
        min: Math.abs(field.min) < 1e15 ? field.min : null, max: Math.abs(field.max) < 1e15 ? field.max : null,
        inputmode: field.kind === "int" ? "numeric" : "decimal",
      });
      return { el: wrap(input), get: () => (input.value === "" ? undefined : Number(input.value)) };
    }
    case "choice": {
      const initial = field.default ?? (field.required ? field.options[0] : "");
      if (field.options.length <= 5 && initial && field.options.every((option) => option.length <= 14)) {
        let current = initial;
        const seg = h("div", { class: "seg", role: "group", id });
        for (const option of field.options) {
          seg.append(h("button", {
            type: "button", "aria-pressed": String(option === current),
            onclick: (event) => {
              current = option;
              for (const other of seg.children) other.setAttribute("aria-pressed", String(other === event.currentTarget));
            },
          }, option));
        }
        return { el: wrap(seg), get: () => (current === field.default ? undefined : current) };
      }
      const select = h("select", { id },
        field.required || field.default ? null : h("option", { value: "" }, "Default"),
        field.options.map((option) => h("option", { value: option }, option)));
      select.value = initial;
      return { el: wrap(select), get: () => blank(select.value) };
    }
    case "file":
    case "files": {
      const files = picker(field, false, onChange);
      return { el: h("div", { class: "field" }, h("span", { class: "label" }, label(field.name)), files.el), get: () => files.value() };
    }
    case "list": {
      const input = h("textarea", { id, rows: 4, placeholder: "One per line", spellcheck: "false" });
      return { el: wrap(input), get: () => {
        const lines = input.value.split("\n").map((line) => line.trim()).filter(Boolean);
        return lines.length ? lines : undefined;
      } };
    }
    case "json": {
      const input = h("textarea", { id, rows: 6, placeholder: "{ }", spellcheck: "false" });
      return { el: wrap(input), get: () => {
        if (!input.value.trim()) return undefined;
        try { return JSON.parse(input.value); } catch { throw new Error(`${label(field.name)} is not valid JSON`); }
      } };
    }
    case "text": {
      const input = field.long
        ? h("textarea", { id, rows: 6, spellcheck: "false", value: field.default ?? "" })
        : h("input", { type: "text", id, value: field.default ?? "", spellcheck: "false" });
      return { el: wrap(input), get: () => blank(input.value), input };
    }
    default: {
      const input = h("input", { type: "text", id, placeholder: field.kind === "dir" ? "Folder path" : "" });
      return { el: wrap(input), get: () => blank(input.value) };
    }
  }
}

async function toolPage(name) {
  const response = await fetch(`/api/tools/${encodeURIComponent(name)}`);
  if (!response.ok) {
    document.title = "Not found · Kimoyo";
    app.replaceChildren(h("section", { class: "hero" },
      h("h1", null, "No such tool"),
      h("p", null, h("a", { href: "/", "data-nav": true }, "See every tool"))));
    return;
  }
  const tool = await response.json();
  document.title = `${title(tool.name)} · Kimoyo`;
  const isFile = (field) => field.kind === "file" || field.kind === "files";
  const main = tool.params.find((field) => isFile(field) && field.required) || tool.params.find(isFile);
  const rest = tool.params.filter((field) => field !== main);
  const required = rest.filter((field) => field.required);
  const optional = rest.filter((field) => !field.required);
  const controls = new Map();
  const options = h("div", { class: "options" });
  const errorBox = h("p", { class: "error", role: "alert" });
  const result = h("div", { class: "result", "aria-live": "polite" });
  const run = h("button", { type: "submit", class: "btn cta xl" }, title(tool.name));
  let primary = null;
  const sync = () => {
    options.hidden = Boolean(primary) && primary.count() === 0;
  };
  primary = main ? picker(main, true, sync) : null;
  if (primary) dropTarget = primary;
  const build = (fields) => fields.map((field) => {
    const made = control(field, sync);
    controls.set(field.name, made);
    return made.el;
  });
  const requiredFields = build(required);
  const optionalFields = build(optional);
  const firstText = required.find((field) => field.kind === "text" && field.long);
  if (firstText) {
    pasteTarget = controls.get(firstText.name).input;
    pasteTarget.classList.add("main");
  }
  const panelKids = [];
  if (requiredFields.length) panelKids.push(h("div", { class: "fields" }, requiredFields));
  if (optionalFields.length) {
    panelKids.push(h("details", { class: requiredFields.length ? "more" : "more solo" },
      h("summary", null, `More options (${optionalFields.length})`),
      h("div", { class: "fields" }, optionalFields)));
  }
  if (panelKids.length) options.append(h("div", { class: "panel" }, panelKids));
  options.append(h("div", { class: "actions" }, run), errorBox);
  async function submit(event) {
    event.preventDefault();
    errorBox.textContent = "";
    result.replaceChildren();
    run.disabled = true;
    run.classList.add("busy");
    try {
      const args = {};
      if (primary) args[main.name] = await primary.value();
      for (const [key, made] of controls) {
        const value = await made.get();
        if (value !== undefined) args[key] = value;
      }
      const body = await api(`/api/tools/${encodeURIComponent(tool.name)}`, args);
      showResult(body);
    } catch (error) {
      errorBox.textContent = error.message;
    } finally {
      run.disabled = false;
      run.classList.remove("busy");
    }
  }
  function showResult(body) {
    const files = body.files || [];
    const elapsed = body.data && body.data.elapsed_ms;
    const tick = h("span", { class: "tick" });
    tick.innerHTML = '<svg viewBox="0 0 24 24"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>';
    const heading = files.length > 1 ? `Your ${files.length} files are ready` : files.length ? "Your file is ready" : "Done";
    const parts = [h("div", { class: "ready" }, tick, h("strong", null, heading),
      elapsed != null ? h("span", null, `Finished in ${duration(elapsed)}`) : null)];
    if (files.length === 1) parts.push(stage(files[0]));
    if (files.length) {
      parts.push(h("div", { class: "outs" }, files.map((file) => {
        const viewable = previewKind(file);
        const open = () => openViewer(file);
        return h("div", { class: "out" },
          h(viewable ? "button" : "div", { type: viewable ? "button" : null, class: "thumb", onclick: viewable ? open : null, "aria-label": viewable ? `Preview ${file.name}` : null },
            file.preview ? h("img", { src: file.preview, alt: "", loading: "lazy" }) : mediaGlyph(file)),
          h("div", { class: "meta" }, h("strong", { title: file.path }, file.name), h("small", null, bytes(file.bytes))),
          viewable ? h("button", { type: "button", class: "btn ghost", onclick: open }, "Preview") : null,
          h("a", { class: "btn cta", href: `${file.url}?download=1`, download: file.name }, "Download"));
      })));
    } else {
      const copy = h("button", { type: "button", class: "btn", onclick: async () => {
        await navigator.clipboard.writeText(body.text);
        copy.textContent = "Copied";
        setTimeout(() => { copy.textContent = "Copy"; }, 1400);
      } }, "Copy");
      parts.push(h("div", { class: "text-out" }, h("pre", null, body.text), copy));
    }
    parts.push(h("div", { class: "again" },
      h("button", { type: "button", class: "btn", onclick: () => { result.replaceChildren(); window.scrollTo({ top: 0, behavior: "smooth" }); } }, "Change options"),
      h("a", { class: "btn ghost", href: location.pathname, "data-nav": true }, "Start over")));
    parts.push(h("details", { class: "raw" }, h("summary", null, "Raw result"), h("pre", null, JSON.stringify(body.data, null, 2))));
    result.replaceChildren(...parts);
    result.scrollIntoView({ behavior: "smooth", block: "start" });
  }
  sync();
  app.replaceChildren(h("div", { class: "tool" },
    h("a", { class: "back", href: "/", "data-nav": true }, "← All tools"),
    h("header", { class: "tool-head" }, icon(tool.category, true), h("h1", null, title(tool.name)), h("p", null, tool.summary)),
    h("form", { onsubmit: submit, novalidate: true }, primary ? primary.el : null, options),
    result));
  if (!primary && firstText) controls.get(firstText.name).input.focus();
}

const NATIVE_IMAGES = new Set(["image/png", "image/jpeg", "image/gif", "image/webp", "image/avif", "image/bmp", "image/svg+xml", "image/x-icon", "image/vnd.microsoft.icon"]);
const TEXT_EXTENSIONS = new Set("txt md markdown csv tsv json jsonl ndjson yaml yml toml xml html htm css js mjs ts srt vtt ini env log sql sh py rs go rb java c h cpp ics vcf tex rtf diff patch pem pub key crt csr asc".split(" "));

function previewKind(file) {
  if (file.type === "application/pdf") return "pdf";
  if (NATIVE_IMAGES.has(file.type)) return "image";
  if (file.preview) return "rendered";
  if (file.type.startsWith("video/")) return "video";
  if (file.type.startsWith("audio/")) return "audio";
  if (file.type.startsWith("text/") || TEXT_EXTENSIONS.has(extension(file.name).toLowerCase())) return "text";
  return null;
}

function mediaGlyph(file) {
  return extension(file.name);
}

function media(file, kind) {
  return kind === "video"
    ? h("video", { src: file.url, controls: true, preload: "metadata", playsinline: true })
    : h("audio", { src: file.url, controls: true, preload: "metadata" });
}

function stage(file) {
  const kind = previewKind(file);
  if (kind === "video" || kind === "audio") return h("div", { class: `stage ${kind}` }, media(file, kind));
  if (!file.preview) return null;
  return h("button", { type: "button", class: "stage", onclick: () => openViewer(file), "aria-label": `Open ${file.name}` },
    h("img", { src: kind === "image" ? file.url : file.preview, alt: file.name }));
}

async function textPreview(file) {
  const box = h("pre", { class: "viewer-text" }, "Loading\u2026");
  try {
    const response = await fetch(file.url, { headers: { Range: "bytes=0-524287" } });
    const text = await response.text();
    box.textContent = file.bytes > 524288 ? `${text}\n\u2026 showing the first 512 KB of ${bytes(file.bytes)}` : text;
  } catch {
    box.textContent = "This file could not be read.";
  }
  return box;
}

async function openViewer(file) {
  const kind = previewKind(file);
  const body = h("div", { class: `viewer-body ${kind}` });
  const dialog = h("dialog", { class: "viewer", "aria-label": file.name },
    h("div", { class: "viewer-bar" },
      h("div", { class: "meta" }, h("strong", null, file.name), h("small", null, bytes(file.bytes))),
      h("a", { class: "btn cta", href: `${file.url}?download=1`, download: file.name }, "Download"),
      h("button", { type: "button", class: "btn ghost close", "aria-label": "Close", onclick: () => dialog.close() }, "\u00d7")),
    body);
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener("close", () => dialog.remove());
  document.body.append(dialog);
  dialog.showModal();
  if (kind === "pdf") body.append(h("iframe", { src: file.url, title: file.name }));
  else if (kind === "image") body.append(h("img", { src: file.url, alt: file.name }));
  else if (kind === "rendered") body.append(h("img", { src: file.preview, alt: file.name }));
  else if (kind === "video" || kind === "audio") body.append(media(file, kind));
  else if (kind === "text") body.append(await textPreview(file));
}

function apiPage() {
  document.title = "API · Kimoyo";
  const base = location.origin;
  const endpoint = (verb, route, text) => h("div", { class: "endpoint" },
    h("code", { class: "route" }, h("span", { class: "verb" }, verb), route), h("p", null, text));
  app.replaceChildren(h("div", { class: "doc" },
    h("h1", null, "API"),
    h("p", null, "Every tool in this app is also a JSON endpoint on this computer. Requests that change anything need the X-Kimoyo header, so other websites cannot call them."),
    endpoint("GET", "/api/tools", "Every tool with its category and summary."),
    endpoint("GET", "/api/search?q=compress pdf", "Find tools by keywords."),
    endpoint("GET", "/api/tools/{name}", "One tool: its parameters, JSON Schema and examples."),
    endpoint("POST", "/api/tools/{name}", "Run a tool. The body is a JSON object of arguments. Files are local paths."),
    endpoint("POST", "/api/upload?name={file}", "Send raw file bytes; the reply has a path to pass to a tool."),
    endpoint("GET", "/files/{id}", "Download a file a tool wrote. Add ?download=1 to save it."),
    h("h2", null, "Examples"),
    h("pre", null, [
      `curl ${base}/api/search?q=resize+image`,
      "",
      `curl -X POST ${base}/api/tools/kebab-case \\`,
      `  -H 'X-Kimoyo: 1' -d '{"text": "Hello Big World"}'`,
      "",
      `curl -X POST ${base}/api/tools/image-resize \\`,
      `  -H 'X-Kimoyo: 1' -d '{"input": "photo.jpg", "width": 800}'`,
    ].join("\n"))));
}

catalog().then((data) => {
  document.getElementById("version").textContent = `v${data.version}`;
});
render();
