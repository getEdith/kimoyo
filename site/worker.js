const repositories = "https://getedith.github.io/kimoyo";

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (!/^\/(apt|rpm|apk)\//.test(url.pathname)) {
      return env.ASSETS.fetch(request);
    }
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Method not allowed", { status: 405, headers: { allow: "GET, HEAD" } });
    }
    const upstream = await fetch(`${repositories}${url.pathname}`, {
      method: request.method,
      headers: { "user-agent": request.headers.get("user-agent") ?? "kimoyo-site" },
      cf: { cacheTtl: 300, cacheEverything: true },
    });
    const response = new Response(upstream.body, upstream);
    response.headers.set("cache-control", "public, max-age=300");
    return response;
  },
};
