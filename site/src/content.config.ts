import { defineCollection } from "astro:content";
import { glob } from "astro/loaders";

export const collections = {
  docs: defineCollection({ loader: glob({ pattern: "*.md", base: "../docs" }) }),
  reference: defineCollection({ loader: glob({ pattern: "*.md", base: "./src/generated/reference" }) }),
};
