export interface DocPage {
  slug: string;
  title: string;
  description: string;
}

export interface DocGroup {
  title: string;
  pages: DocPage[];
}

export const docGroups: DocGroup[] = [
  {
    title: "Start here",
    pages: [
      { slug: "", title: "Overview", description: "Kimoyo documentation: install the single-binary CLI, run hundreds of local tools, and connect AI agents over MCP." },
      { slug: "getting-started", title: "Getting started", description: "Install Kimoyo, run your first tools on images, PDFs and text, and connect an AI agent in a few minutes." },
      { slug: "installation", title: "Installation", description: "Install Kimoyo with npm, bun, pnpm, yarn, curl, cargo or a prebuilt binary on macOS, Linux and Windows; update and uninstall." },
    ],
  },
  {
    title: "Using the CLI",
    pages: [
      { slug: "cli", title: "CLI reference", description: "How Kimoyo commands work: positional arguments and flags, argument kinds, stdin, file inputs, output naming, batch inputs, JSON output and exit codes." },
      { slug: "recipes", title: "Recipes", description: "Real multi-step Kimoyo workflows: web-ready photos, invoice PDFs, CSV cleanup and charts, social images, podcast audio and JWTs." },
      { slug: "library", title: "Rust library", description: "Use Kimoyo as a Rust crate: call any tool in-process with kimoyo::run, or typed functions for image, video and audio work." },
      { slug: "formats", title: "Supported formats", description: "Every input and output format Kimoyo reads and writes for images, PDF, documents, audio, video containers, data and archives." },
    ],
  },
  {
    title: "AI agents",
    pages: [
      { slug: "mcp", title: "MCP server", description: "Kimoyo's built-in MCP server: compact and direct modes, strict JSON Schema validation, examples, resource links, errors and concurrency." },
      { slug: "agents", title: "Agent setup", description: "Connect Kimoyo to Claude Code, Codex, Cursor, VS Code, Windsurf, Gemini CLI, Zed, Cline, Continue or any stdio MCP client." },
    ],
  },
  {
    title: "Project",
    pages: [
      { slug: "benchmarks", title: "Benchmarks", description: "How fast Kimoyo is: startup time, binary size and task timings, how they are measured and how to reproduce them." },
      { slug: "performance", title: "Performance", description: "Why Kimoyo starts in milliseconds and stays small: native in-process work, an optimized build, lossless edits, streaming and a compact MCP surface." },
      { slug: "architecture", title: "Architecture", description: "How Kimoyo is built: one registry declaration feeds the CLI, the MCP server, the docs and the tests, on a pure-Rust stack." },
      { slug: "limitations", title: "Limitations", description: "What Kimoyo does not do yet, from video re-encoding to AVIF input, and why." },
      { slug: "faq", title: "FAQ", description: "Answers to common questions about Kimoyo: privacy, size, speed, platforms, aliases, scripting, agents and licensing." },
      { slug: "troubleshooting", title: "Troubleshooting", description: "Fixes for common Kimoyo problems: PATH, npm optional dependencies, macOS quarantine, invalid arguments and agent setup." },
    ],
  },
];

export const docPages: DocPage[] = docGroups.flatMap((group) => group.pages);

export const standalonePages: Record<string, string> = { benchmarks: "/benchmarks/" };

export function docHref(slug: string): string {
  if (standalonePages[slug]) return standalonePages[slug];
  return slug ? `/docs/${slug}/` : "/docs/";
}

export function docPage(slug: string): DocPage | undefined {
  return docPages.find((page) => page.slug === slug);
}
