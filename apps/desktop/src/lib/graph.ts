// The memory graph without a screen: what is shown at a moment, where everything sits, and how a pointer or a key finds it.
// Nothing here is random, so the same memory always draws the same way.
import type { GraphEdge, GraphEdgeKind, GraphNode, GraphWeek, MemoryGraphData } from "./api.ts";
import type { Formats } from "./i18n/format.ts";

export type Filters = { fact: boolean; preference: boolean; learning: boolean; waiting: boolean; replaced: boolean };
export type Shown = { nodes: GraphNode[]; edges: GraphEdge[] };
export type Body = { x: number; y: number; vx: number; vy: number; held: boolean };
export type Layout = Map<string, Body>;
export type View = { k: number; x: number; y: number };
export type Direction = "left" | "right" | "up" | "down";

export const WEEK = 7 * 86_400_000;
export const firstFilters = (): Filters => ({ fact: true, preference: true, learning: true, waiting: true, replaced: false });

/** When each replaced memory stopped holding: when what took its place was written. */
export function replacedAt(graph: MemoryGraphData): Map<string, number> {
  const at = new Map(graph.nodes.map((n) => [n.id, n.at]));
  const out = new Map<string, number>();
  for (const e of graph.edges) {
    if (e.kind === "replaced") out.set(e.to, at.get(e.from) ?? 0);
  }
  return out;
}

/** What is on the screen with these filters, as memory stood at `moment` (`null` is now). */
export function shown(graph: MemoryGraphData, filters: Filters, moment: number | null): Shown {
  const replaced = replacedAt(graph);
  const memories = new Map<string, GraphNode>();
  for (const node of graph.nodes) {
    if (!node.memory || (moment !== null && node.at > moment)) continue;
    let status = node.memory.status;
    if (moment !== null && status === "replaced" && (replaced.get(node.id) ?? 0) > moment) status = "active";
    if (!filters[node.memory.kind]) continue;
    if (status === "waiting" && !filters.waiting) continue;
    if ((status === "replaced" || status === "expired") && !filters.replaced) continue;
    memories.set(node.id, status === node.memory.status ? node : { ...node, memory: { ...node.memory, status } });
  }
  // Everything else is there for the memories it holds; gathered subjects stand for theirs.
  const kept = new Set(memories.keys());
  const byId = new Map(graph.nodes.map((n) => [n.id, n]));
  for (const node of memories.values()) kept.add(node.owner);
  for (const e of graph.edges) {
    if ((e.kind === "about" || e.kind === "learned_in") && memories.has(e.from)) kept.add(e.to);
  }
  if (graph.grouped) {
    for (const node of graph.nodes) {
      if (node.kind === "subject" && (moment === null || node.at <= moment)) {
        kept.add(node.id);
        kept.add(node.owner);
      }
    }
  }
  return {
    nodes: graph.nodes.filter((n) => kept.has(n.id) && byId.has(n.id)).map((n) => memories.get(n.id) ?? n),
    edges: graph.edges.filter((e) => kept.has(e.from) && kept.has(e.to)),
  };
}

/** The nodes whose words or subject hold the search; `null` when nothing is searched for. */
export function matches(nodes: GraphNode[], query: string): Set<string> | null {
  const wanted = query.trim().toLowerCase();
  if (!wanted) return null;
  return new Set(nodes.filter((n) => `${n.label} ${n.memory?.subject ?? ""}`.toLowerCase().includes(wanted)).map((n) => n.id));
}

export function neighbours(edges: GraphEdge[], id: string): Set<string> {
  const out = new Set([id]);
  for (const e of edges) {
    if (e.from === id) out.add(e.to);
    if (e.to === id) out.add(e.from);
  }
  return out;
}

export function radius(node: GraphNode): number {
  if (node.kind === "agent") return 18;
  if (node.kind === "scope") return 15;
  if (node.kind === "subject") return 9 + Math.min(10, Math.sqrt(node.count));
  return node.kind === "memory" ? 8 : 6;
}

const GOLDEN = Math.PI * (3 - Math.sqrt(5));
const SPRINGS: Record<GraphEdgeKind, { rest: number; pull: number }> = {
  holds: { rest: 110, pull: 0.03 },
  about: { rest: 55, pull: 0.09 },
  learned_in: { rest: 80, pull: 0.02 },
  replaced: { rest: 45, pull: 0.05 },
  related: { rest: 80, pull: 0.02 },
  similar: { rest: 80, pull: 0.01 },
};
/** Nodes farther apart than this do not push each other, which keeps a large graph cheap. */
const REACH = 170;
const PUSH = 2600;

/** Keep where known nodes are and give new ones a place: beside something they are joined to, or on a spiral. */
export function place(layout: Layout, nodes: GraphNode[], edges: GraphEdge[]): Layout {
  const next: Layout = new Map();
  nodes.forEach((node, i) => {
    const known = layout.get(node.id);
    if (known) {
      next.set(node.id, known);
      return;
    }
    const joined = edges.find((e) => (e.to === node.id && next.has(e.from)) || (e.from === node.id && next.has(e.to)));
    const near = joined ? next.get(joined.to === node.id ? joined.from : joined.to) : undefined;
    const spread = near ? 30 : 28 * Math.sqrt(i);
    next.set(node.id, { x: (near?.x ?? 0) + spread * Math.cos(i * GOLDEN), y: (near?.y ?? 0) + spread * Math.sin(i * GOLDEN), vx: 0, vy: 0, held: false });
  });
  return next;
}

/** One step of the simulation. `heat` goes from 1 down to 0 as the graph comes to rest. */
export function step(layout: Layout, nodes: GraphNode[], edges: GraphEdge[], heat: number): void {
  const bodies = nodes.map((n) => layout.get(n.id)).filter((b): b is Body => !!b);
  const cells = new Map<number, number[]>();
  const key = (cx: number, cy: number) => cx * 100_003 + cy;
  bodies.forEach((b, i) => {
    const k = key(Math.floor(b.x / REACH), Math.floor(b.y / REACH));
    const cell = cells.get(k);
    if (cell) cell.push(i);
    else cells.set(k, [i]);
  });
  for (let i = 0; i < bodies.length; i += 1) {
    const a = bodies[i];
    const cx = Math.floor(a.x / REACH);
    const cy = Math.floor(a.y / REACH);
    for (let dx = -1; dx <= 1; dx += 1) {
      for (let dy = -1; dy <= 1; dy += 1) {
        for (const j of cells.get(key(cx + dx, cy + dy)) ?? []) {
          if (j <= i) continue;
          const b = bodies[j];
          let x = a.x - b.x;
          let y = a.y - b.y;
          let square = x * x + y * y;
          if (square > REACH * REACH) continue;
          if (square < 0.01) {
            // Two on the same spot part in a direction that depends only on which they are.
            x = Math.cos((i + j) * GOLDEN);
            y = Math.sin((i + j) * GOLDEN);
            square = 1;
          }
          const force = (PUSH * heat) / Math.max(square, 64);
          const length = Math.sqrt(square);
          a.vx += (x / length) * force;
          a.vy += (y / length) * force;
          b.vx -= (x / length) * force;
          b.vy -= (y / length) * force;
        }
      }
    }
  }
  for (const e of edges) {
    const a = layout.get(e.from);
    const b = layout.get(e.to);
    if (!a || !b) continue;
    const x = b.x - a.x;
    const y = b.y - a.y;
    const length = Math.hypot(x, y) || 1;
    const { rest, pull } = SPRINGS[e.kind];
    const force = ((length - rest) / length) * pull * heat;
    a.vx += x * force;
    a.vy += y * force;
    b.vx -= x * force;
    b.vy -= y * force;
  }
  for (const b of bodies) {
    if (b.held) {
      b.vx = 0;
      b.vy = 0;
      continue;
    }
    b.vx = Math.max(-30, Math.min(30, (b.vx - b.x * 0.008 * heat) * 0.82));
    b.vy = Math.max(-30, Math.min(30, (b.vy - b.y * 0.008 * heat) * 0.82));
    b.x += b.vx;
    b.y += b.vy;
  }
}

export const COOLING = 0.985;
export const COLD = 0.02;

/** Run the simulation without drawing it until it rests or `more` says to stop for now. Returns the heat that is left. */
export function advance(layout: Layout, nodes: GraphNode[], edges: GraphEdge[], heat: number, more: () => boolean = () => true): number {
  let left = heat;
  while (left > COLD) {
    step(layout, nodes, edges, left);
    left *= COOLING;
    if (!more()) break;
  }
  return left;
}

/** The view that shows every node inside `width` × `height`. */
export function fit(layout: Layout, nodes: GraphNode[], width: number, height: number): View {
  const bodies = nodes.map((n) => layout.get(n.id)).filter((b): b is Body => !!b);
  if (!bodies.length) return { k: 1, x: width / 2, y: height / 2 };
  const xs = bodies.map((b) => b.x);
  const ys = bodies.map((b) => b.y);
  const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const room = 48;
  const k = Math.min(1.4, (width - room * 2) / Math.max(1, right - left), (height - room * 2) / Math.max(1, bottom - top));
  const scale = Math.max(ZOOM.min, k);
  return { k: scale, x: width / 2 - ((left + right) / 2) * scale, y: height / 2 - ((top + bottom) / 2) * scale };
}

export const ZOOM = { min: 0.1, max: 4 };

/** Zoom while the point at (`x`, `y`) of the screen stays where it is. */
export function zoomAt(view: View, factor: number, x: number, y: number): View {
  const k = Math.max(ZOOM.min, Math.min(ZOOM.max, view.k * factor));
  return { k, x: x - ((x - view.x) / view.k) * k, y: y - ((y - view.y) / view.k) * k };
}

/** The node under a point of the screen. */
export function hit(layout: Layout, nodes: GraphNode[], view: View, x: number, y: number): GraphNode | null {
  let found: GraphNode | null = null;
  let nearest = Infinity;
  for (const node of nodes) {
    const b = layout.get(node.id);
    if (!b) continue;
    const distance = Math.hypot(b.x * view.k + view.x - x, b.y * view.k + view.y - y);
    if (distance <= radius(node) * view.k + 5 && distance < nearest) {
      found = node;
      nearest = distance;
    }
  }
  return found;
}

/** The node an arrow key moves to: the closest one in that direction, preferring what is straight ahead. */
export function toward(layout: Layout, nodes: GraphNode[], from: string | null, direction: Direction): string | null {
  const start = from ? layout.get(from) : undefined;
  if (!start) return nodes[0]?.id ?? null;
  const [dx, dy] = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] }[direction];
  let best = from;
  let score = Infinity;
  for (const node of nodes) {
    const b = layout.get(node.id);
    if (!b || node.id === from) continue;
    const ahead = (b.x - start.x) * dx + (b.y - start.y) * dy;
    const aside = Math.abs((b.x - start.x) * dy - (b.y - start.y) * dx);
    if (ahead <= 0 || aside > ahead * 2.5) continue;
    if (ahead + aside * 2 < score) {
      best = node.id;
      score = ahead + aside * 2;
    }
  }
  return best;
}

/** What learning did in the week that holds `moment`. */
export function weekOf(weeks: GraphWeek[], moment: number): GraphWeek {
  return weeks.find((w) => moment >= w.start && moment < w.start + WEEK) ?? { start: moment, learned: 0, reinforced: 0, corrected: 0 };
}

/** The first moment anything on the graph existed. */
export function firstDay(graph: MemoryGraphData, now: number): number {
  return graph.nodes.reduce((first, n) => Math.min(first, n.at), now);
}

/** A moment on the timeline, in the person's own time zone: with the hour while the whole graph spans less than two days. */
export function momentLabel(ms: number, span: number, formats: Pick<Formats, "day" | "stamp">): string {
  return span < 2 * 86_400_000 ? formats.stamp(ms) : formats.day(ms, { year: "numeric", month: "short", day: "numeric" });
}

/** A name that wants to be drawn under its shape: the box it would take, and how much it matters (lower first). */
export interface Caption {
  id: string;
  left: number;
  top: number;
  width: number;
  height: number;
  rank: number;
}

/** Names of this rank or lower are always drawn: what is pointed at, and the owners the graph is read around. */
export const ALWAYS_NAMED = 1;

/**
 * Which names to draw, so they do not cover each other or other shapes: the ones that always show first, then the rest in order of
 * rank, each only where there is room. A name left out comes back when the graph is zoomed or the shape is pointed at.
 */
export function placeCaptions(captions: Caption[], shapes: { id: string; x: number; y: number; r: number }[]): Set<string> {
  const placed: Caption[] = [];
  const overlaps = (a: Caption, b: Caption) => a.left < b.left + b.width && b.left < a.left + a.width && a.top < b.top + b.height && b.top < a.top + a.height;
  const covers = (a: Caption, s: { x: number; y: number; r: number }) => {
    const dx = s.x - Math.max(a.left, Math.min(s.x, a.left + a.width));
    const dy = s.y - Math.max(a.top, Math.min(s.y, a.top + a.height));
    return dx * dx + dy * dy < s.r * s.r;
  };
  for (const caption of [...captions].sort((a, b) => a.rank - b.rank || a.top - b.top || a.left - b.left)) {
    if (caption.rank > ALWAYS_NAMED && (placed.some((other) => overlaps(caption, other)) || shapes.some((s) => s.id !== caption.id && covers(caption, s)))) continue;
    placed.push(caption);
  }
  return new Set(placed.map((c) => c.id));
}
