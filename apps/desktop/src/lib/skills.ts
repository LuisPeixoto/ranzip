// What the screens say about a skill's packages (ADR-0064). The rules themselves are the backend's.
import type { SkillPackage } from "./api.ts";

/** Whether a package holds native code: a wheel built for one system, which runs only in a container. */
export const isNativePackage = (p: Pick<SkillPackage, "ecosystem" | "url">): boolean =>
  p.ecosystem === "pypi" && !p.url.endsWith("-none-any.whl");

/** The processor a native wheel was built for, when its file name says. */
export const processorOf = (url: string): string | null =>
  /_(x86_64|amd64)\.whl$/.test(url) ? "x86-64" : /_(aarch64|arm64)\.whl$/.test(url) ? "ARM64" : null;

/** The two ends of a SHA-256, enough to compare by eye. */
export const shortHash = (sha256: string): string => `${sha256.slice(0, 4)}…${sha256.slice(-4)}`;
