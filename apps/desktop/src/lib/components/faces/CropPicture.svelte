<script lang="ts">
  import { type Cut, MAX_ZOOM, moved, OUTPUT_SIDE, payload, square, wholeCut } from "../../crop.ts";
  import { t } from "../../i18n/index.ts";
  import { Button, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** Move and zoom a chosen picture, then cut it square and make it small. `onuse` gets the result as a `data:` address. */
  let { open = $bindable(false), picture, limit, onuse }: { open?: boolean; picture: HTMLImageElement | null; limit: number; onuse: (address: string) => void } = $props();

  const VIEW = 240;
  let canvas = $state<HTMLCanvasElement | null>(null);
  let cut = $state<Cut>({ zoom: 1, x: 0, y: 0 });
  let held: { x: number; y: number } | null = null;

  onOpen(
    () => open,
    () => {
      if (picture) cut = wholeCut(picture.naturalWidth, picture.naturalHeight);
    },
  );

  function draw(on: HTMLCanvasElement, background: string | null) {
    const pen = on.getContext("2d");
    if (!pen || !picture) return;
    const from = square(picture.naturalWidth, picture.naturalHeight, cut);
    pen.clearRect(0, 0, on.width, on.height);
    if (background) {
      pen.fillStyle = background;
      pen.fillRect(0, 0, on.width, on.height);
    }
    pen.imageSmoothingQuality = "high";
    pen.drawImage(picture, from.x, from.y, from.side, from.side, 0, 0, on.width, on.height);
  }

  $effect(() => {
    if (open && canvas) draw(canvas, null);
  });

  function move(dx: number, dy: number) {
    if (picture) cut = moved(picture.naturalWidth, picture.naturalHeight, cut, dx, dy, VIEW);
  }
  const zoom = (to: number) => (cut = { ...cut, zoom: Math.min(MAX_ZOOM, Math.max(1, to)) });

  function key(e: KeyboardEvent) {
    const step: Record<string, [number, number]> = { ArrowLeft: [-12, 0], ArrowRight: [12, 0], ArrowUp: [0, -12], ArrowDown: [0, 12] };
    if (step[e.key]) move(...step[e.key]);
    else if (e.key === "+" || e.key === "=") zoom(cut.zoom + 0.25);
    else if (e.key === "-") zoom(cut.zoom - 0.25);
    else return;
    e.preventDefault();
  }

  function use() {
    const small = document.createElement("canvas");
    small.width = small.height = OUTPUT_SIDE;
    draw(small, null);
    let address = small.toDataURL("image/png");
    // A photograph can be too large as a PNG: it is saved as a JPEG, which has no transparency, so on white.
    if (payload(address).bytes > limit) {
      draw(small, "white");
      address = small.toDataURL("image/jpeg", 0.85);
    }
    open = false;
    onuse(address);
  }
</script>

<Modal bind:open title={t("agents.cropPicture.title")} icon="user" size="sm">
  <div class="flex flex-col items-center gap-3">
    <p class="text-sm text-muted">{t("agents.cropPicture.dragOrArrows")}</p>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      role="group"
      aria-label={t("agents.cropPicture.position")}
      tabindex="0"
      class="size-60 cursor-grab touch-none overflow-hidden rounded-3xl border border-line outline-none focus-visible:ring-2 focus-visible:ring-accent-ink/60 active:cursor-grabbing"
      onkeydown={key}
      onpointerdown={(e) => {
        held = { x: e.clientX, y: e.clientY };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onpointermove={(e) => {
        if (!held) return;
        move(e.clientX - held.x, e.clientY - held.y);
        held = { x: e.clientX, y: e.clientY };
      }}
      onpointerup={() => (held = null)}
      onpointercancel={() => (held = null)}
    >
      <canvas bind:this={canvas} width={VIEW * 2} height={VIEW * 2} class="size-60"></canvas>
    </div>
    <label class="flex w-60 items-center gap-3 text-sm text-muted">
      {t("agents.cropPicture.zoom")}
      <input type="range" min="1" max={MAX_ZOOM} step="0.05" value={cut.zoom} oninput={(e) => zoom(Number(e.currentTarget.value))} class="flex-1 accent-accent" />
    </label>
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon="check" onclick={use}>{t("agents.cropPicture.use")}</Button>
  {/snippet}
</Modal>
