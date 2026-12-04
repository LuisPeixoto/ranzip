// An exported agent or team file carries its picture as one very long line. On screen it is shortened; what is copied is the
// whole file.

import { t } from "./i18n/index.ts";

const PICTURE = /^( {2}image: "data:image\/[a-z]+;base64,)([A-Za-z0-9+/=]+)"$/m;

/** A mark of the picture's bytes, so that two shortened lines differ when the pictures do. */
function mark(data: string): string {
  let hash = 2166136261;
  for (let i = 0; i < data.length; i++) hash = Math.imul(hash ^ data.charCodeAt(i), 16777619) >>> 0;
  return hash.toString(16).padStart(8, "0");
}

export function shortPicture(file: string): string {
  return file.replace(PICTURE, (_, start: string, data: string) => [start, t("agentFile.shortPicture", { mark: mark(data), size: Math.ceil((data.length * 3) / 4 / 1024) }), '"'].join(""));
}
