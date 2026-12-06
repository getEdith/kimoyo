import { satteri } from "@astrojs/markdown-satteri";
import sitemap from "@astrojs/sitemap";
import { defineConfig } from "astro/config";
import { docLinks } from "./src/lib/doc-links.mjs";

export default defineConfig({
  site: "https://kimoyo.pulkit.page",
  trailingSlash: "always",
  build: { format: "directory" },
  integrations: [sitemap({ filter: (page) => !page.includes("/404") })],
  markdown: {
    processor: satteri({
      features: { smartPunctuation: false },
      hastPlugins: [docLinks],
    }),
    shikiConfig: {
      themes: { light: "github-light", dark: "github-dark-default" },
      defaultColor: false,
    },
  },
});
