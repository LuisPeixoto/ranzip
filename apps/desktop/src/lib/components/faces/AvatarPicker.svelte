<script lang="ts">
  import { errorText, type Face, picturePut } from "../../api.ts";
  import { payload } from "../../crop.ts";
  import { searchFaces, typedFace } from "../../emoji.ts";
  import { t } from "../../i18n/index.ts";
  import { Avatar, Button, Callout, Input } from "../../ui/index.ts";
  import { pictures } from "../../ui/pictures.svelte.ts";
  import CropPicture from "./CropPicture.svelte";

  /** What an agent or a team looks like: a picture, or an emoji, on a colour. Changes the face given; nothing is saved here. */
  let { face, onchange }: { face: Face; onchange: (next: Face) => void } = $props();

  /** The most bytes of a saved picture; the backend refuses more. */
  const LIMIT = 256 * 1024;
  const SOURCE_LIMIT = 20 * 1024 * 1024;
  const KINDS = ["image/png", "image/jpeg", "image/webp"];
  const COLOURS = [
    { value: "accent", name: t("colour.accent"), paint: "bg-accent" },
    { value: "info", name: t("colour.info"), paint: "bg-info" },
    { value: "ok", name: t("colour.ok"), paint: "bg-ok" },
    { value: "warn", name: t("colour.warn"), paint: "bg-warn" },
    { value: "err", name: t("colour.err"), paint: "bg-err" },
    { value: "muted", name: t("colour.muted"), paint: "bg-muted" },
  ];

  let query = $state("");
  let chooser = $state<HTMLInputElement | null>(null);
  let chosen = $state<HTMLImageElement | null>(null);
  let cutting = $state(false);
  let error = $state<string | null>(null);
  const shown = $derived(searchFaces(query, (key) => t(key)));

  // Key order is kept, so choosing and undoing leaves the definition as it was.
  const change = (part: Partial<Face>) => {
    const next = { ...face, ...part };
    if (!next.image) delete next.image;
    onchange(next);
  };

  function read(file: File | undefined) {
    if (!file) return;
    error = null;
    if (!KINDS.includes(file.type) || file.size > SOURCE_LIMIT) {
      error = t("agents.avatarPicker.notAPicture");
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => (error = t("agents.avatarPicker.unreadable"));
    reader.onload = () => {
      const image = new Image();
      image.onerror = () => (error = t("agents.avatarPicker.unreadable"));
      image.onload = () => {
        chosen = image;
        cutting = true;
      };
      image.src = String(reader.result);
    };
    reader.readAsDataURL(file);
  }

  async function keep(address: string) {
    try {
      const hash = await picturePut(payload(address).data);
      pictures.keep(hash, address);
      change({ image: hash });
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<div class="space-y-3.5">
  <div class="flex items-center gap-3.5">
    <Avatar emoji={face.emoji} color={face.color} image={face.image} size="xl" />
    <div class="relative space-y-1.5">
      <div class="flex flex-wrap gap-2">
        <Button size="sm" icon="paperclip" onclick={() => chooser?.click()}>{t("agents.avatarPicker.choose")}</Button>
        {#if face.image}<Button size="sm" variant="subtle" onclick={() => change({ image: null })}>{t("agents.avatarPicker.useEmoji")}</Button>{/if}
      </div>
      <p class="text-xs text-muted">{t("agents.avatarPicker.hint")}</p>
      <input bind:this={chooser} type="file" accept={KINDS.join(",")} class="sr-only" tabindex="-1" aria-hidden="true" onchange={(e) => { read(e.currentTarget.files?.[0]); e.currentTarget.value = ""; }} />
    </div>
  </div>
  {#if error}<Callout tone="err" title={t("agents.avatarPicker.couldNot")}>{error}</Callout>{/if}
  <div class="flex gap-2">
    <Input class="min-w-0 flex-1" icon="search" bind:value={query} placeholder={t("agents.avatarPicker.search")} aria-label={t("agents.avatarPicker.search")} />
    <Input class="w-32" value="" maxlength={64} placeholder={t("agents.avatarPicker.orType")} aria-label={t("agents.avatarPicker.anyEmoji")} onchange={(e) => { const input = e.target as HTMLInputElement; const typed = typedFace(input.value); if (typed) change({ emoji: typed }); input.value = ""; }} />
  </div>
  <div class="flex max-h-28 flex-wrap gap-1 overflow-y-auto" role="group" aria-label={t("agents.avatarPicker.emoji")}>
    {#each shown as e (e)}
      <button type="button" class="grid size-8 place-items-center rounded-lg text-lg transition hover:bg-hover {face.emoji === e ? 'bg-accent-soft ring-2 ring-accent-ink ring-inset' : ''}" aria-pressed={face.emoji === e} aria-label={t("agents.agentDefinition.face2", { e })} onclick={() => change({ emoji: e })}>{e}</button>
    {:else}
      <p class="text-sm text-muted">{t("agents.avatarPicker.noMatch")}</p>
    {/each}
  </div>
  <div class="flex flex-wrap gap-3" role="group" aria-label={t("agents.avatarPicker.colour")}>
    {#each COLOURS as colour (colour.value)}
      <button type="button" class="size-6 rounded-full transition {colour.paint} {face.color === colour.value ? 'ring-2 ring-accent-ink ring-offset-2 ring-offset-panel' : 'opacity-85 hover:opacity-100'}" aria-pressed={face.color === colour.value} aria-label={colour.name} title={colour.name} onclick={() => change({ color: colour.value })}></button>
    {/each}
  </div>
</div>

<CropPicture bind:open={cutting} picture={chosen} limit={LIMIT} onuse={keep} />
