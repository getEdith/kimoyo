export interface Category {
  slug: string;
  label: string;
  blurb: string;
}

export const categories: Category[] = [
  { slug: "image", label: "Images", blurb: "Convert, compress, resize, crop, filters, metadata removal, watermarks, background removal" },
  { slug: "pdf", label: "PDF", blurb: "Merge, split, compress, AES-256 protect, watermark, render pages, extract text, DOCX and PPTX to PDF" },
  { slug: "media", label: "Audio and video", blurb: "Trim, fade, normalize to LUFS, tempo and pitch, waveforms; lossless MP4 and MOV trim and mute" },
  { slug: "data", label: "Data, JSON and CSV", blurb: "Format, validate and convert JSON, CSV, YAML, TOML, XML and SQL, charts, mock data" },
  { slug: "developer", label: "Developer", blurb: "Regex, JWT, UUIDs, encodings, URLs, timestamps, cron, curl to code, semver, subnets" },
  { slug: "text", label: "Text", blurb: "Counts and readability, case conversion, line tools, extraction, diffs, Markdown, slugs" },
  { slug: "design", label: "Design and color", blurb: "QR codes, barcodes, SVG, favicons, social images, mockups, palettes, CSS generators" },
  { slug: "files", label: "Files and archives", blurb: "Hashes, zip and tar, streaming AES-256-GCM encryption, duplicate finder" },
  { slug: "security", label: "Security and privacy", blurb: "SSH and PEM keys, passwords, passphrases, TOTP" },
  { slug: "business", label: "Business and documents", blurb: "Invoices, receipts, quotes and letters as PDF" },
  { slug: "social", label: "Social media", blurb: "Platform-aware character counts, threads and hashtags" },
  { slug: "utilities", label: "Calculators and converters", blurb: "Finance, units, dates, time zones and everyday math" },
];

export function categoryLabel(slug: string): string {
  return categories.find((category) => category.slug === slug)?.label ?? slug;
}
