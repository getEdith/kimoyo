import catalog from "../generated/reference/catalog.json";
import { categories } from "../data/categories";
import { rounded } from "./rounded.mjs";

export interface CatalogTool {
  name: string;
  category: string;
  summary: string;
  writesFiles: boolean;
  aliases: string[];
}

export const tools: CatalogTool[] = catalog.tools;
export const version: string = catalog.version;
export const toolCount = rounded(tools.length);
export const aliasCount = rounded(tools.reduce((sum, tool) => sum + tool.aliases.length, 0));

export const categoryCounts = categories.map((category) => ({
  ...category,
  count: tools.filter((tool) => tool.category === category.slug).length,
}));
