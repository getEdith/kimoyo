import data from "../generated/reference/tools.json";

export interface ToolExample {
  title: string;
  arguments: Record<string, unknown>;
  cli: string;
  outputIncludes?: string;
}

interface SchemaProperty {
  type?: string | string[];
  description?: string;
  enum?: string[];
  minimum?: number;
  maximum?: number;
  minLength?: number;
  maxLength?: number;
  minItems?: number;
  maxItems?: number;
  default?: unknown;
}

export interface ToolDoc {
  name: string;
  category: string;
  summary: string;
  writesFiles: boolean;
  aliases: string[];
  inputSchema: { properties?: Record<string, SchemaProperty>; required?: string[] };
  examples?: ToolExample[];
}

export interface ParameterRow {
  name: string;
  flag: string;
  fileAlternative: string | null;
  type: string;
  required: boolean;
  defaultValue: string | null;
  description: string;
}

export const toolDocs = data as ToolDoc[];

export function toolHref(tool: { name: string; category: string }): string {
  return `/docs/tools/${tool.category}/${tool.name}/`;
}

export function toolsIn(category: string): ToolDoc[] {
  return toolDocs.filter((tool) => tool.category === category).sort((a, b) => a.name.localeCompare(b.name));
}

const fileNote = /\s*\((path to an existing file|paths to existing files|path to an existing folder)\)/;
const requiredNote = /\s*Required unless `[a-z0-9_]+` is given\./;

function typeOf(name: string, property: SchemaProperty): string {
  const description = property.description ?? "";
  if (property.enum) return `one of: ${property.enum.join(", ")}`;
  const kind = Array.isArray(property.type) ? "json" : property.type;
  if (kind === "json") return "JSON object or array";
  if (kind === "boolean") return "flag";
  if (kind === "integer") return `integer, ${property.minimum} to ${property.maximum}`;
  if (kind === "number") return `number, ${property.minimum} to ${property.maximum}`;
  if (kind === "array") {
    if (description.includes("(paths to existing files)")) return `${property.minItems} to ${property.maxItems} file paths`;
    return `list of ${property.minItems} to ${property.maxItems} values`;
  }
  if (description.includes("(path to an existing file)")) return "path to a file";
  if (description.includes("(path to an existing folder)")) return "path to a folder";
  if (name === "output") return "output path";
  return `text, ${property.minLength} to ${property.maxLength} characters`;
}

export function parameters(tool: ToolDoc): ParameterRow[] {
  const properties = tool.inputSchema.properties ?? {};
  const required = new Set(tool.inputSchema.required ?? []);
  const names = Object.keys(properties);
  return names
    .filter((name) => !(name.endsWith("_file") && names.includes(name.slice(0, -5))))
    .map((name) => {
      const property = properties[name];
      const description = property.description ?? "";
      const fileKey = `${name}_file`;
      return {
        name,
        flag: `--${name.replaceAll("_", "-")}`,
        fileAlternative: names.includes(fileKey) ? `--${fileKey.replaceAll("_", "-")}` : null,
        type: typeOf(name, property),
        required: required.has(name) || requiredNote.test(description),
        defaultValue: property.default === undefined ? null : JSON.stringify(property.default),
        description: description.replace(fileNote, "").replace(requiredNote, "").trim(),
      };
    });
}

export function mcpCall(tool: ToolDoc): string {
  const first = tool.examples?.[0];
  return JSON.stringify({ name: tool.name, arguments: first ? first.arguments : {} }, null, 2);
}
