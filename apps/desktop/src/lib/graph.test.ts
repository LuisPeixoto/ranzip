import assert from "node:assert/strict";
import { test } from "node:test";
import type { GraphEdge, GraphNode, MemoryGraphData } from "./api.ts";
import { COLD, advance, firstDay, firstFilters, fit, hit, matches, neighbours, place, shown, step, toward, weekOf, WEEK, zoomAt, momentLabel, type Layout, placeCaptions } from "./graph.ts";
import { formatsFor } from "./i18n/format.ts";

const node = (id: string, kind: GraphNode["kind"], over: Partial<GraphNode> = {}): GraphNode => ({ id, kind, label: id, at: 0, owner: "", memory: null, run: null, count: 0, ...over });
const memory = (id: string, at: number, over: Partial<NonNullable<GraphNode["memory"]>> = {}) =>
  node(id, "memory", { at, owner: "a:1", memory: { kind: "fact", status: "active", learned: false, reviewed: true, quote: null, subject: null, uses: 0, ...over } });
const edge = (from: string, to: string, kind: GraphEdge["kind"]): GraphEdge => ({ from, to, kind });

const graph: MemoryGraphData = {
  nodes: [node("a:1", "agent", { at: 10 }), node("s:launch", "subject", { owner: "a:1", at: 10 }), memory("m:old", 10, { status: "replaced" }), memory("m:new", 100), memory("m:wait", 200, { status: "waiting", kind: "preference" }), node("t:talk", "conversation", { at: 100 })],
  edges: [edge("a:1", "s:launch", "holds"), edge("m:old", "s:launch", "about"), edge("m:new", "s:launch", "about"), edge("a:1", "m:wait", "holds"), edge("m:new", "m:old", "replaced"), edge("m:new", "t:talk", "learned_in")],
  weeks: [{ start: 0, learned: 2, reinforced: 1, corrected: 0 }],
  memories: 3,
  grouped: false,
};
const ids = (nodes: GraphNode[]) => nodes.map((n) => n.id);

test("what was replaced is hidden until asked for, and the past shows it as it then stood", () => {
  assert.deepEqual(ids(shown(graph, firstFilters(), null).nodes), ["a:1", "s:launch", "m:new", "m:wait", "t:talk"]);
  assert.ok(ids(shown(graph, { ...firstFilters(), replaced: true }, null).nodes).includes("m:old"));
  const then = shown(graph, firstFilters(), 50);
  assert.deepEqual(ids(then.nodes), ["a:1", "s:launch", "m:old"]);
  assert.equal(then.nodes[2].memory?.status, "active");
  assert.equal(graph.nodes[2].memory?.status, "replaced", "the graph itself is not changed");
});

test("filters take memories and what only they held, and no edge is left hanging", () => {
  const without = shown(graph, { ...firstFilters(), fact: false }, null);
  assert.deepEqual(ids(without.nodes), ["a:1", "m:wait"]);
  assert.deepEqual(without.edges, [edge("a:1", "m:wait", "holds")]);
  assert.deepEqual(shown(graph, { ...firstFilters(), fact: false, waiting: false }, null).nodes, []);
});

test("gathered subjects stay with their owner", () => {
  const gathered: MemoryGraphData = { nodes: [node("a:1", "agent"), node("s:x", "subject", { owner: "a:1", count: 2000 })], edges: [edge("a:1", "s:x", "holds")], weeks: [], memories: 2000, grouped: true };
  assert.equal(shown(gathered, firstFilters(), null).nodes.length, 2);
});

test("searching, neighbours, weeks and the first day", () => {
  assert.equal(matches(graph.nodes, "  "), null);
  assert.deepEqual([...(matches(graph.nodes, "LAUNCH") ?? [])], ["s:launch"]);
  assert.deepEqual([...neighbours(graph.edges, "m:new")].sort(), ["m:new", "m:old", "s:launch", "t:talk"]);
  assert.equal(weekOf(graph.weeks, WEEK - 1).learned, 2);
  assert.equal(weekOf(graph.weeks, WEEK).learned, 0);
  assert.equal(firstDay(graph, 999), 10);
});

test("the layout comes to the same rest every time, with nothing on top of anything", () => {
  const run = () => {
    const layout = place(new Map(), graph.nodes, graph.edges);
    advance(layout, graph.nodes, graph.edges, 1);
    return layout;
  };
  const a = run();
  assert.deepEqual(a, run());
  // In slices, as the screen does it for those who asked for less motion, it ends in the same place.
  const sliced = place(new Map(), graph.nodes, graph.edges);
  let heat = 1;
  let slices = 0;
  while (heat > COLD) {
    let steps = 7;
    heat = advance(sliced, graph.nodes, graph.edges, heat, () => (steps -= 1) > 0);
    slices += 1;
  }
  assert.ok(slices > 1);
  assert.deepEqual(sliced, a);
  const bodies = [...a.values()];
  for (const [i, p] of bodies.entries()) {
    assert.ok(Number.isFinite(p.x) && Number.isFinite(p.y) && Math.hypot(p.vx, p.vy) < 1);
    for (const q of bodies.slice(i + 1)) assert.ok(Math.hypot(p.x - q.x, p.y - q.y) > 16);
  }
});

test("a node that is held stays, nodes on one spot part, and known places are kept", () => {
  const two = [node("x", "subject"), node("y", "subject")];
  const layout: Layout = new Map([
    ["x", { x: 0, y: 0, vx: 0, vy: 0, held: true }],
    ["y", { x: 0, y: 0, vx: 0, vy: 0, held: false }],
  ]);
  step(layout, two, [], 1);
  assert.deepEqual([layout.get("x")?.x, layout.get("x")?.y], [0, 0]);
  assert.ok(Math.hypot(layout.get("y")?.x ?? 0, layout.get("y")?.y ?? 0) > 1);
  const more = place(layout, [...two, node("z", "subject")], [edge("x", "z", "about")]);
  assert.equal(more.get("y"), layout.get("y"));
  assert.ok(Math.hypot(more.get("z")?.x ?? 999, more.get("z")?.y ?? 999) <= 31);
  assert.ok(COLD < 1);
});

test("a large graph steps fast enough to be drawn sixty times a second", () => {
  const nodes = Array.from({ length: 500 }, (_, i) => memory(`m:${i}`, i));
  const edges = nodes.slice(1).map((n, i) => edge(`m:${Math.floor(i / 8)}`, n.id, "about"));
  const layout = place(new Map(), nodes, edges);
  for (let i = 0; i < 60; i += 1) step(layout, nodes, edges, 1);
  const started = performance.now();
  for (let i = 0; i < 30; i += 1) step(layout, nodes, edges, 0.5);
  const each = (performance.now() - started) / 30;
  assert.ok(each < 12, `a step took ${each.toFixed(1)} ms`);
});

test("fitting, zooming, pointing and moving with the arrows", () => {
  const nodes = [node("l", "subject"), node("r", "subject"), node("d", "subject")];
  const at = (x: number, y: number) => ({ x, y, vx: 0, vy: 0, held: false });
  const layout: Layout = new Map([["l", at(0, 0)], ["r", at(1000, 0)], ["d", at(0, 400)]]);
  const view = fit(layout, nodes, 600, 400);
  for (const p of layout.values()) {
    const [x, y] = [p.x * view.k + view.x, p.y * view.k + view.y];
    assert.ok(x >= 0 && x <= 600 && y >= 0 && y <= 400, `${x},${y}`);
  }
  const closer = zoomAt(view, 2, view.x, view.y);
  assert.deepEqual([closer.x, closer.y, closer.k], [view.x, view.y, view.k * 2]);
  assert.equal(zoomAt(view, 1000, 0, 0).k, 4);
  assert.equal(hit(layout, nodes, view, 1000 * view.k + view.x, view.y)?.id, "r");
  assert.equal(hit(layout, nodes, view, 5, 5), null);
  assert.equal(toward(layout, nodes, "l", "right"), "r");
  assert.equal(toward(layout, nodes, "l", "down"), "d");
  assert.equal(toward(layout, nodes, "l", "left"), "l", "nothing that way");
  assert.equal(toward(layout, nodes, null, "up"), "l");
  assert.deepEqual(fit(new Map(), [], 100, 50), { k: 1, x: 50, y: 25 });
});

test("the timeline speaks the person's own time", () => {
  const zone = process.env.TZ;
  process.env.TZ = "America/Sao_Paulo";
  try {
    const formats = formatsFor("en");
    const at = Date.UTC(2026, 11, 5, 1, 30); // 22:30 on the 4th there, three hours behind
    assert.match(momentLabel(at, 60_000, formats), /^Dec 4, 2026\D+22:30$/);
    assert.equal(momentLabel(at, 10 * 86_400_000, formats), "Dec 4, 2026");
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

test("names do not cover each other or other shapes, and owners and what is pointed at are always named", () => {
  const box = (id: string, left: number, top: number, rank: number) => ({ id, left, top, width: 100, height: 14, rank });
  const shapes = [{ id: "d", x: 400, y: 107, r: 10 }];
  const shownNames = placeCaptions(
    [box("owner", 0, 0, 1), box("pointed", 40, 0, 0), box("a", 60, 6, 2), box("b", 200, 0, 2), box("c", 360, 100, 3), box("d", 600, 0, 3)],
    shapes,
  );
  assert.ok(shownNames.has("owner") && shownNames.has("pointed"), "owners and the pointed one stay");
  assert.ok(!shownNames.has("a"), "a subject under another name is left out");
  assert.ok(shownNames.has("b") && shownNames.has("d"));
  assert.ok(!shownNames.has("c"), "a conversation name over another shape is left out");
});
