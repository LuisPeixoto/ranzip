<script lang="ts">
  import { untrack } from "svelte";

  import type { GraphEdge, GraphNode } from "../api.ts";
  import { shorten } from "../format.ts";
  import { COLD, COOLING, type Direction, type Layout, type View, advance, fit, hit, neighbours, place, radius, step, toward, zoomAt, placeCaptions } from "../graph.ts";
  import { cn } from "./cn.ts";

  /**
   * The graph of what is remembered, on a canvas. Shapes tell the kinds apart (a disc is a fact, a diamond a preference, a
   * triangle something learned, a ring a subject, a square a conversation), so colour never carries it alone. It takes the
   * focus: the arrows move between nodes, Enter opens one, Escape lets go, + and − zoom, 0 fits.
   */
  let {
    nodes,
    edges,
    dim = null,
    selected = $bindable(null),
    label,
    describe,
    class: klass = "",
  }: {
    nodes: GraphNode[];
    edges: GraphEdge[];
    /** What a search found; everything else is faded. */
    dim?: Set<string> | null;
    selected?: string | null;
    label: string;
    /** What is said when the arrows reach a node. */
    describe: (node: GraphNode) => string;
    class?: string;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let cursor = $state<string | null>(null);
  let hovered = $state<string | null>(null);
  const said = $derived.by(() => {
    const node = nodes.find((n) => n.id === cursor);
    return node ? describe(node) : "";
  });

  // The positions are not reactive: the canvas is drawn from them by hand, sixty times a second while they move.
  let layout: Layout = new Map();
  let view: View = { k: 1, x: 0, y: 0 };
  let size = { width: 0, height: 0 };
  let heat = 0;
  let quiet = false;
  let frame = 0;
  /** The view follows the graph until the person moves it. */
  let following = true;
  let colors: Record<string, string> = {};
  let font = "";

  const still = () => window.matchMedia("(prefers-reduced-motion)").matches;

  function readColors() {
    if (!canvas) return;
    const style = getComputedStyle(canvas);
    font = style.fontFamily;
    const names = ["accent", "accent-soft", "info", "ok", "warn", "fg", "muted", "faint", "line-strong", "panel", "panel-2"];
    colors = Object.fromEntries(names.map((name) => [name, style.getPropertyValue(`--${name}`).trim()]));
  }

  function schedule() {
    if (!frame) frame = requestAnimationFrame(tick);
  }

  /** Milliseconds of each frame spent bringing the graph to rest unseen, so that the screen stays awake. */
  const SLICE = 12;

  function tick() {
    frame = 0;
    if (quiet && heat > COLD) {
      const until = performance.now() + SLICE;
      heat = advance(layout, nodes, edges, heat, () => performance.now() < until);
      if (heat > COLD) {
        schedule();
        return;
      }
    } else if (heat > COLD) {
      step(layout, nodes, edges, heat);
      heat *= COOLING;
    }
    if (following) view = fit(layout, nodes, size.width, size.height);
    draw();
    if (heat > COLD) schedule();
  }

  $effect(() => {
    const [all, joins] = [nodes, edges];
    untrack(() => {
      const fresh = layout.size === 0;
      layout = place(layout, all, joins);
      // With less motion asked for, the graph is only drawn once it has come to rest.
      quiet = still();
      heat = fresh ? 1 : 0.4;
      schedule();
    });
  });

  $effect(() => {
    void [dim, selected, cursor, hovered];
    untrack(schedule);
  });

  $effect(() => {
    const element = canvas;
    if (!element) return;
    readColors();
    const resized = new ResizeObserver(([entry]) => {
      size = { width: entry.contentRect.width, height: entry.contentRect.height };
      const ratio = window.devicePixelRatio || 1;
      element.width = Math.round(size.width * ratio);
      element.height = Math.round(size.height * ratio);
      schedule();
    });
    resized.observe(element);
    const themed = new MutationObserver(() => {
      readColors();
      schedule();
    });
    themed.observe(document.documentElement, { attributes: true });
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      zoom(Math.exp(-event.deltaY * 0.0015), event.offsetX, event.offsetY);
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => {
      resized.disconnect();
      themed.disconnect();
      element.removeEventListener("wheel", wheel);
      cancelAnimationFrame(frame);
      frame = 0;
    };
  });

  export function zoom(factor: number, x = size.width / 2, y = size.height / 2) {
    following = false;
    view = zoomAt(view, factor, x, y);
    schedule();
  }

  export function showAll() {
    following = true;
    schedule();
  }

  const tone = (node: GraphNode) => (node.memory?.kind === "preference" ? colors.info : node.memory?.kind === "learning" ? colors.ok : colors.accent);

  function shape(c: CanvasRenderingContext2D, node: GraphNode, x: number, y: number, r: number) {
    c.beginPath();
    if (node.kind === "conversation") c.roundRect(x - r, y - r, r * 2, r * 2, r / 3);
    else if (node.memory?.kind === "preference") {
      c.moveTo(x, y - r * 1.3);
      c.lineTo(x + r * 1.3, y);
      c.lineTo(x, y + r * 1.3);
      c.lineTo(x - r * 1.3, y);
      c.closePath();
    } else if (node.memory?.kind === "learning") {
      c.moveTo(x, y - r * 1.3);
      c.lineTo(x + r * 1.3, y + r);
      c.lineTo(x - r * 1.3, y + r);
      c.closePath();
    } else c.arc(x, y, r, 0, Math.PI * 2);
  }

  const isOwner = (node: GraphNode) => node.kind === "agent" || node.kind === "scope";

  function captionText(c: CanvasRenderingContext2D, node: GraphNode, focused: boolean): string {
    c.font = `${isOwner(node) ? 600 : 400} ${isOwner(node) ? 12.5 : 11}px ${font}`;
    return shorten(node.count ? `${node.label} · ${node.count}` : node.label, focused ? 70 : 24);
  }

  function caption(c: CanvasRenderingContext2D, node: GraphNode, x: number, y: number, focused: boolean) {
    const strong = isOwner(node);
    const text = captionText(c, node, focused);
    c.setLineDash([]);
    c.lineWidth = 3;
    c.strokeStyle = colors.panel;
    c.strokeText(text, x, y);
    c.fillStyle = focused || strong ? colors.fg : node.kind === "conversation" ? colors.faint : colors.muted;
    c.fillText(text, x, y);
  }

  function draw() {
    const c = canvas?.getContext("2d");
    if (!c) return;
    const ratio = window.devicePixelRatio || 1;
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    c.clearRect(0, 0, size.width, size.height);
    const focus = hovered ?? cursor ?? selected;
    const near = focus ? neighbours(edges, focus) : null;
    const bright = (id: string) => (near ? near.has(id) : dim ? dim.has(id) : true);
    const at = (id: string) => {
      const b = layout.get(id);
      return b ? { x: b.x * view.k + view.x, y: b.y * view.k + view.y } : null;
    };
    const k = Math.max(0.55, Math.min(1.5, view.k));

    for (const edge of edges) {
      const a = at(edge.from);
      const b = at(edge.to);
      if (!a || !b) continue;
      const lit = near ? edge.from === focus || edge.to === focus : !dim || (dim.has(edge.from) && dim.has(edge.to));
      c.globalAlpha = lit ? 1 : 0.18;
      const accent = edge.kind === "related" || edge.kind === "similar";
      c.strokeStyle = accent ? colors.accent : edge.kind === "holds" || edge.kind === "about" ? colors["line-strong"] : colors.faint;
      c.lineWidth = edge.kind === "similar" ? 0.8 : edge.kind === "learned_in" ? 1 : 1.3;
      c.setLineDash(edge.kind === "similar" ? [4, 4] : edge.kind === "learned_in" ? [1, 4] : []);
      c.beginPath();
      c.moveTo(a.x, a.y);
      c.lineTo(b.x, b.y);
      c.stroke();
      if (edge.kind === "replaced") {
        const angle = Math.atan2(b.y - a.y, b.x - a.x);
        const tip = { x: b.x - Math.cos(angle) * 11 * k, y: b.y - Math.sin(angle) * 11 * k };
        c.setLineDash([]);
        c.beginPath();
        c.moveTo(tip.x - Math.cos(angle - 0.45) * 8, tip.y - Math.sin(angle - 0.45) * 8);
        c.lineTo(tip.x, tip.y);
        c.lineTo(tip.x - Math.cos(angle + 0.45) * 8, tip.y - Math.sin(angle + 0.45) * 8);
        c.stroke();
      }
    }

    c.textAlign = "center";
    c.textBaseline = "top";
    for (const node of nodes) {
      const p = at(node.id);
      if (!p || p.x < -80 || p.y < -80 || p.x > size.width + 80 || p.y > size.height + 80) continue;
      const r = radius(node) * k;
      const old = node.memory?.status === "replaced" || node.memory?.status === "expired";
      c.globalAlpha = (bright(node.id) ? 1 : 0.18) * (old ? 0.45 : 1);
      c.setLineDash([]);
      shape(c, node, p.x, p.y, r);
      if (node.kind === "memory") {
        c.fillStyle = tone(node);
        c.fill();
      } else {
        c.fillStyle = node.kind === "agent" ? colors["accent-soft"] : node.kind === "conversation" ? colors["panel-2"] : colors.panel;
        if (node.kind === "agent") {
          c.fillStyle = colors.panel;
          c.fill();
          c.fillStyle = colors["accent-soft"];
        }
        c.fill();
        c.strokeStyle = node.kind === "agent" ? colors.accent : node.kind === "conversation" ? colors.faint : colors.muted;
        c.lineWidth = 1.8;
        c.stroke();
      }
      if (node.memory?.status === "waiting") {
        c.setLineDash([3, 3]);
        c.strokeStyle = colors.warn;
        c.lineWidth = 2;
        shape(c, node, p.x, p.y, r + 3);
        c.stroke();
        c.setLineDash([]);
      }
      if (node.id === selected || node.id === cursor) {
        c.beginPath();
        c.arc(p.x, p.y, r * 1.3 + 6, 0, Math.PI * 2);
        c.strokeStyle = node.id === cursor ? colors.fg : colors.accent;
        c.lineWidth = 2;
        c.stroke();
      }
    }
    // Names go on after every shape, and only where there is room for them (placeCaptions).
    const wanted = nodes.flatMap((node) => {
      const p = at(node.id);
      if (!p || p.x < -80 || p.y < -80 || p.x > size.width + 80 || p.y > size.height + 80) return [];
      const pointedAt = node.id === (hovered ?? cursor);
      const named = pointedAt || isOwner(node) || (node.kind === "subject" && view.k > 0.45) || (node.kind === "conversation" && view.k > 0.75);
      if (!named) return [];
      const text = captionText(c, node, pointedAt); // sets the font the width is measured in
      const width = c.measureText(text).width + 6;
      const top = p.y + radius(node) * k * 1.3 + 5;
      const rank = pointedAt ? 0 : isOwner(node) ? 1 : node.kind === "subject" ? 2 : 3;
      return [{ node, x: p.x, y: top, pointedAt, box: { id: node.id, left: p.x - width / 2, top, width, height: 15, rank } }];
    });
    const circles = nodes.flatMap((node) => {
      const p = at(node.id);
      return p ? [{ id: node.id, x: p.x, y: p.y, r: radius(node) * k }] : [];
    });
    const drawn = placeCaptions(wanted.map((w) => w.box), circles);
    // The pointed one last, so nothing is drawn over its words.
    for (const w of [...wanted].sort((a, b) => Number(a.pointedAt) - Number(b.pointedAt))) {
      if (!drawn.has(w.node.id)) continue;
      c.globalAlpha = w.pointedAt || bright(w.node.id) ? 1 : 0.18;
      caption(c, w.node, w.x, w.y, w.pointedAt);
    }
    c.globalAlpha = 1;
  }

  let drag: { id: string | null; x: number; y: number; moved: boolean } | null = null;

  function down(event: PointerEvent) {
    if (event.button !== 0) return;
    canvas?.setPointerCapture(event.pointerId);
    const node = hit(layout, nodes, view, event.offsetX, event.offsetY);
    drag = { id: node?.id ?? null, x: event.offsetX, y: event.offsetY, moved: false };
    cursor = null;
  }

  function move(event: PointerEvent) {
    if (!drag) {
      hovered = hit(layout, nodes, view, event.offsetX, event.offsetY)?.id ?? null;
      return;
    }
    const dx = event.offsetX - drag.x;
    const dy = event.offsetY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    drag.moved = true;
    following = false;
    const body = drag.id ? layout.get(drag.id) : undefined;
    if (body) {
      body.held = true;
      body.x = (event.offsetX - view.x) / view.k;
      body.y = (event.offsetY - view.y) / view.k;
      if (!still()) heat = Math.max(heat, 0.25);
    } else view = { ...view, x: view.x + dx, y: view.y + dy };
    [drag.x, drag.y] = [event.offsetX, event.offsetY];
    schedule();
  }

  function up() {
    if (!drag) return;
    const body = drag.id ? layout.get(drag.id) : undefined;
    if (body) body.held = false;
    if (!drag.moved) selected = drag.id;
    drag = null;
  }

  /** Move the view so that a node reached with the keyboard is on it. */
  function reveal(id: string) {
    const b = layout.get(id);
    if (!b) return;
    const [x, y] = [b.x * view.k + view.x, b.y * view.k + view.y];
    if (x > 40 && y > 40 && x < size.width - 40 && y < size.height - 40) return;
    following = false;
    view = { ...view, x: size.width / 2 - b.x * view.k, y: size.height / 2 - b.y * view.k };
  }

  const ARROWS: Record<string, Direction> = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" };

  function key(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const direction = ARROWS[event.key];
    if (direction) {
      cursor = toward(layout, nodes, cursor ?? selected, direction);
      hovered = null;
      if (cursor) reveal(cursor);
    } else if (event.key === "Enter" && cursor) selected = cursor;
    else if (event.key === "Escape" && (cursor || selected)) [cursor, selected] = [null, null];
    else if (event.key === "+" || event.key === "=") zoom(1.25);
    else if (event.key === "-") zoom(0.8);
    else if (event.key === "0") showAll();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class={cn("relative min-h-0 overflow-hidden rounded-xl outline-none focus-visible:ring-3 focus-visible:ring-accent-ink/40", klass)} role="application" aria-label={label} tabindex="0" onkeydown={key}>
  <canvas
    bind:this={canvas}
    class={cn("absolute inset-0 size-full touch-none", hovered ? "cursor-pointer" : "cursor-grab active:cursor-grabbing")}
    aria-hidden="true"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    onpointerleave={() => (hovered = null)}
  ></canvas>
  <span class="sr-only" aria-live="polite">{said}</span>
</div>
