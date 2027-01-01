import { glob } from "astro/loaders";
import { defineCollection } from "astro:content";

// The documentation lives in the repository's docs/ folder, where it also reads well on GitHub.
export const collections = { docs: defineCollection({ loader: glob({ base: "../docs", pattern: "*.md" }) }) };
