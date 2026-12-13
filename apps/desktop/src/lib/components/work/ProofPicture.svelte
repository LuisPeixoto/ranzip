<script lang="ts">
  import { workProofPicture, type ProofImage } from "../../api.ts";
  import { oneLine } from "../../plan.ts";

  /** A picture a proof kept, read from the copy's records when it is shown. Its description is plain text. */
  let { work, image, caption }: { work: string; image: ProofImage; caption: string } = $props();

  let address = $state<string | null>(null);
  let failed = $state(false);
  $effect(() => {
    const [id, hash, mime] = [work, image.hash, image.mime];
    let current = true;
    address = null;
    failed = false;
    workProofPicture(id, hash, mime).then(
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
    {:else if !failed}
      <span class="size-4 animate-pulse rounded-full bg-line" aria-hidden="true"></span>
    {/if}
  </div>
  <figcaption class="truncate text-xs text-muted">{caption}</figcaption>
</figure>
