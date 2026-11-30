// What the screens say about a skill's packages (ADR-0064). The rules themselves are the backend's.
import type { SkillPackage } from "./api.ts";

/** Whether a package holds native code: a wheel built for one system, which runs only in a container. */
export const isNativePackage = (p: Pick<SkillPackage, "ecosystem" | "url">): boolean =>
  p.ecosystem === "pypi" && !p.url.endsWith("-none-any.whl");

/** The two ends of a SHA-256, enough to compare by eye. */
export const shortHash = (sha256: string): string => `${sha256.slice(0, 4)}…${sha256.slice(-4)}`;
