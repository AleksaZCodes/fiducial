import type { NextConfig } from "next";

// Only used when `[cms] editor = "keystatic"`; Tina serves its own admin.
// Next writes an AGENTS.md of its own on first `dev`; the product has one already.
const config: NextConfig = { reactStrictMode: true, poweredByHeader: false, agentRules: false };

export default config;
