const repoBlob = "https://github.com/pulkitxm/kimoyo/blob/main";
const origin = "https://repo.invalid";

function isReference(fileURL) {
  const path = fileURL ? decodeURIComponent(fileURL.pathname) : "";
  return path.includes("/generated/reference/") || path.includes("/docs/tools/");
}

function pagePath(pathname) {
  const match = pathname.match(/^\/docs\/(?:(tools)\/)?([^/]+)\.md$/i);
  if (!match) return null;
  const [, tools, name] = match;
  const base = tools ? "/docs/tools/" : "/docs/";
  if (!tools && name.toLowerCase() === "benchmarks") return "/benchmarks/";
  return name.toLowerCase() === "readme" ? base : `${base}${name}/`;
}

export function siteHref(href, inReference) {
  if (!href || /^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith("/") || href.startsWith("#")) {
    return href;
  }
  const from = inReference ? `${origin}/docs/tools/page.md` : `${origin}/docs/page.md`;
  const url = new URL(href, from);
  const page = pagePath(url.pathname);
  if (page) return `${page}${url.hash}`;
  return `${repoBlob}${url.pathname}${url.hash}`;
}

export const docLinks = {
  name: "kimoyo-doc-links",
  element: {
    filter: ["a"],
    visit(node, ctx) {
      const href = node.properties?.href;
      if (typeof href !== "string") return;
      const next = siteHref(href, isReference(ctx.fileURL));
      if (next !== href) ctx.setProperty(node, "href", next);
    },
  },
};
