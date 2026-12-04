// Cutting a square out of a picture a person chose, before it is made small (ADR-0084). Pure; the canvas work is in the
// component.

/** The side of the picture that is saved. */
export const OUTPUT_SIDE = 256;
export const MAX_ZOOM = 4;

/** What is being cut: how close, and the centre in the picture's own pixels. */
export interface Cut {
  zoom: number;
  x: number;
  y: number;
}

export interface Square {
  x: number;
  y: number;
  side: number;
}

const between = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

export const wholeCut = (width: number, height: number): Cut => ({ zoom: 1, x: width / 2, y: height / 2 });

/** The square a cut takes: as large as the zoom allows and never past an edge. */
export function square(width: number, height: number, cut: Cut): Square {
  const side = Math.min(width, height) / between(cut.zoom, 1, MAX_ZOOM);
  return { side, x: between(cut.x - side / 2, 0, width - side), y: between(cut.y - side / 2, 0, height - side) };
}

/** The cut after a drag of `dx`, `dy` on a preview `view` pixels wide: the picture follows the pointer. */
export function moved(width: number, height: number, cut: Cut, dx: number, dy: number, view: number): Cut {
  const now = square(width, height, cut);
  const each = now.side / view;
  const next = square(width, height, { zoom: cut.zoom, x: now.x + now.side / 2 - dx * each, y: now.y + now.side / 2 - dy * each });
  return { zoom: cut.zoom, x: next.x + next.side / 2, y: next.y + next.side / 2 };
}

/** The base64 of a `data:` address and how many bytes it stands for. */
export function payload(address: string): { data: string; bytes: number } {
  const data = address.slice(address.indexOf(",") + 1);
  const padding = data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0;
  return { data, bytes: Math.max(0, (data.length / 4) * 3 - padding) };
}
