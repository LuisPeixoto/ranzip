<script lang="ts">
  import { workProofPicture, type ProofImage } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { oneLine } from "../../plan.ts";

  /** A picture a proof kept, read from the copy's records when it is shown. Its description is plain text. */
  let { work, image, caption }: { work: string; image: ProofImage; caption: string } = $props();

  let address = $state<string | null>(null);
  let failed = $state(false);
  // By the id and the hash, which are text: the object is replaced whenever the proofs are read again, and the picture is the same.
  const id = $derived(work);
  const hash = $derived(image.hash);
  $effect(() => {
    const [mine, name] = [id, hash];
    let current = true;
    address = null;
    failed = false;
    workProofPicture(mine, name).then(
      (url) => current && (address = url),
      () => current && (failed = true),
    );
    return () => {
      current = false;
    };
  });
</script>

<figure class="m-0 flex min-w-0 flex-col gap-1">
  <div class="flex h-36 items-center justify-center overflow-hidden rounded-lg border border-line bg-sunken">
    {#if address}
      <img src={address} alt={oneLine(image.alt) || caption} class="max-h-full max-w-full object-contain" />
    {:else if failed}
      <span class="px-2 text-center text-xs text-muted">{t("review.proofs.pictureGone")}</span>
    {:else}
      <span class="size-4 animate-pulse rounded-full bg-line" aria-hidden="true"></span>
    {/if}
  </div>
  <figcaption class="truncate text-xs text-muted">{caption}</figcaption>
</figure>
