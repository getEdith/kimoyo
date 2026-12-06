import { docGroups, docHref } from "../data/docs";
import { categoryCounts } from "./catalog";

export interface NavLink {
  href: string;
  label: string;
  count?: number;
}

export interface NavGroup {
  title: string;
  links: NavLink[];
}

export const navGroups: NavGroup[] = [
  ...docGroups.map((group) => ({
    title: group.title,
    links: group.pages.map((page) => ({ href: docHref(page.slug), label: page.title })),
  })),
  {
    title: "Tool reference",
    links: [
      { href: "/docs/tools/", label: "All categories" },
      ...categoryCounts.map((category) => ({ href: `/docs/tools/${category.slug}/`, label: category.label, count: category.count })),
    ],
  },
];

const flat = navGroups.flatMap((group) => group.links);

export function neighbours(href: string): { previous?: NavLink; next?: NavLink } {
  const index = flat.findIndex((link) => link.href === href);
  if (index === -1) return {};
  return { previous: flat[index - 1], next: flat[index + 1] };
}
