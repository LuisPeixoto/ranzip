<script lang="ts">
  import { untrack } from "svelte";

  import { ago } from "../../format.ts";
  import { t } from "../../i18n/index.ts";
  import type { Severity, Work } from "../../api.ts";
  import { severityLook } from "../../review.ts";
  import { oneLine, visibleText } from "../../plan.ts";
  import { canAccept, heldKeys, isApprovedPicture, proofCounts, reviewRows, statusLook } from "../../proofs.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { Badge, Button, Callout, Icon, Spinner } from "../../ui/index.ts";
  import ProofPicture from "./ProofPicture.svelte";

  /**
   * What proves the work (ADR-0109) and who reviewed it (ADR-0110): each acceptance criterion and each approved screen with how it stands,
   * the pictures the proofs kept, and the reviews by agents that wrote none of the work. What a run found and what a reviewer wrote are shown
   * as plain text. Only a person accepts a criterion no machine can prove, by name.
   */
  let { item, now }: { item: Work; now: number } = $props();

  // Read again when the work or its last commit changes, by id and time (text and numbers), never by the object that is replaced on every
  // read: a derived value that comes out the same does not wake the effect.
  const workId = $derived(item.id);
  const stamp = $derived(item.updated_at);
  $effect(() => {
    const id = workId;
    void stamp;
    open = null;
    untrack(() => void work.loadProofs(id));
  });
  const proving = $derived(work.provingId === item.id);
  const ranElsewhere = $derived(work.provingId !== null && work.provingId !== item.id);
  let confirming = $state<string | null>(null);
  const sayFinding = (severity: Severity, file: string | null | undefined, line: number | null | undefined, text: string): string => {
    const place = file ? `${oneLine(file)}${line ? `:${line}` : ""}` : null;
    const how = severityLook(severity).text;
    return place ? t("review.proofs.findingAt", { severity: how, place, text: oneLine(text) }) : t("review.proofs.finding", { severity: how, text: oneLine(text) });
  };

  const view = $derived(work.proofs);
  const counts = $derived(view ? proofCounts(view) : { held: 0, total: 0 });
  const reviews = $derived(reviewRows(item.reviews, view?.tip ?? null));
  let open = $state<string | null>(null);
  // Files that are not handed over until a person says so (ADR-0114).
  const held = $derived(item.held_back ?? []);
  let accepting = $state<string | null>(null);
</script>

<section class="px-4 py-3" aria-labelledby="review-proofs">
  <div class="mb-2 flex flex-wrap items-center gap-2">
    <h4 id="review-proofs" class="flex-1 text-sm font-semibold">{t("review.proofs.title")}</h4>
    {#if view?.required}
      <Badge tone={counts.held === counts.total ? "ok" : "warn"}>{t("review.proofs.counts", { held: counts.held, total: counts.total })}</Badge>
      <Button size="sm" icon="refresh" disabled={work.provingId !== null || ranElsewhere || item.status === "running"} onclick={() => work.runProofs(item.id)}>{t("review.proofs.run")}</Button>
    {/if}
  </div>

  {#if !view && work.proofsError}
    <Callout tone="warn">{t("review.proofs.error", { why: oneLine(work.proofsError) })}</Callout>
    <div class="mt-2"><Button size="sm" icon="refresh" onclick={() => work.loadProofs(item.id)}>{t("review.proofs.retry")}</Button></div>
  {:else if !view}
    <p class="flex items-center gap-2 text-sm text-muted"><Spinner size={14} />{t("common.loading")}</p>
  {:else if !view.required}
    <p class="text-sm text-muted">{t("review.proofs.notRequired")}</p>
  {:else}
    {#if proving}<p class="mb-2 flex items-center gap-2 text-sm text-muted"><Spinner size={14} />{t("review.proofs.running")}</p>{/if}
    {#if !view.browser}<div class="mb-2"><Callout tone="warn">{t("review.proofs.noBrowser")}</Callout></div>{/if}

    <p class="mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("review.proofs.criteria")}</p>
    <ul class="divide-y divide-line-soft rounded-xl border border-line">
      {#each view.criteria as c (c.criterion)}
        {@const look = statusLook(c.status)}
        <li class="px-3 py-2">
          <div class="flex flex-wrap items-center gap-2">
            <span class="mono shrink-0 text-sm">{c.criterion}</span>
            <Badge tone={look.tone}>{t(look.key)}</Badge>
            {#if c.accepted_by}<span class="min-w-0 flex-1 truncate text-xs text-muted">{t("review.proofs.acceptedBy", { who: oneLine(c.accepted_by) })}</span>{:else}<span class="flex-1"></span>{/if}
            {#if c.detail || c.images.length > 0}
              <Button size="sm" variant="ghost" aria-label={t("review.proofs.detailsOf", { name: c.criterion })} onclick={() => (open = open === c.criterion ? null : c.criterion)} aria-expanded={open === c.criterion}>{t("review.proofs.details")}</Button>
            {/if}
            {#if canAccept(c.status) && confirming !== c.criterion}
              <Button size="sm" icon="check" aria-label={t("review.proofs.acceptOf", { criterion: c.criterion })} disabled={work.busy || proving} onclick={() => (confirming = c.criterion)}>{t("review.proofs.accept")}</Button>
            {/if}
          </div>
          {#if confirming === c.criterion}
            <div class="mt-2 flex flex-wrap items-center gap-2 rounded-lg bg-sunken px-3 py-2" role="group" aria-label={t("review.proofs.acceptOf", { criterion: c.criterion })}>
              <p class="min-w-0 flex-1 basis-56 text-sm">{t("review.proofs.confirmAccept", { criterion: c.criterion })}</p>
              <Button size="sm" variant="ghost" onclick={() => (confirming = null)}>{t("common.cancel")}</Button>
              <Button size="sm" icon="check" disabled={work.busy} onclick={() => { confirming = null; void work.acceptCriterion(item.id, c.criterion, t("review.proofs.accepted", { criterion: c.criterion })); }}>{t("review.proofs.confirm")}</Button>
            </div>
          {/if}
          {#if open === c.criterion}
            {#if c.detail}<p class="mt-1.5 text-xs break-words whitespace-pre-wrap text-muted">{visibleText(c.detail)}</p>{/if}
            {#if c.images.length > 0}
              <div class="mt-2 grid grid-cols-1 gap-2 @md:grid-cols-2">
                {#each c.images as image, i (`${image.hash}:${i}`)}<ProofPicture work={item.id} {image} caption={oneLine(image.alt) || c.criterion} />{/each}
              </div>
            {/if}
          {/if}
        </li>
      {/each}
    </ul>

    {#if view.screens.length > 0}
      <p class="mt-3 mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("review.proofs.screens")}</p>
      <ul class="divide-y divide-line-soft rounded-xl border border-line">
        {#each view.screens as s (s.screen)}
          {@const look = statusLook(s.status)}
          <li class="px-3 py-2">
            <div class="flex flex-wrap items-center gap-2">
              <span class="mono min-w-0 grow basis-1/3 text-sm break-words">{oneLine(s.screen)}</span>
              <Badge tone={look.tone}>{t(look.key)}</Badge>
              {#if s.detail || s.images.length > 0}
                <Button size="sm" variant="ghost" aria-label={t("review.proofs.detailsOf", { name: oneLine(s.screen) })} onclick={() => (open = open === s.screen ? null : s.screen)} aria-expanded={open === s.screen}>{t("review.proofs.details")}</Button>
              {/if}
              {#if canAccept(s.status) && confirming !== s.screen}
                <Button size="sm" icon="check" aria-label={t("review.proofs.acceptOf", { criterion: oneLine(s.screen) })} disabled={work.busy || proving} onclick={() => (confirming = s.screen)}>{t("review.proofs.accept")}</Button>
              {/if}
            </div>
            {#if s.accepted_by}<p class="mt-1 text-xs break-words text-muted">{t("review.proofs.acceptedBy", { who: oneLine(s.accepted_by) })}</p>{/if}
            {#if confirming === s.screen}
              <div class="mt-2 flex flex-wrap items-center gap-2 rounded-lg bg-sunken px-3 py-2" role="group" aria-label={t("review.proofs.acceptOf", { criterion: oneLine(s.screen) })}>
                <p class="min-w-0 flex-1 basis-56 text-sm">{t("review.proofs.confirmAccept", { criterion: oneLine(s.screen) })}</p>
                <Button size="sm" variant="ghost" onclick={() => (confirming = null)}>{t("common.cancel")}</Button>
                <Button size="sm" icon="check" disabled={work.busy} onclick={() => { confirming = null; void work.acceptCriterion(item.id, s.screen, t("review.proofs.accepted", { criterion: oneLine(s.screen) })); }}>{t("review.proofs.confirm")}</Button>
              </div>
            {/if}
            {#if open === s.screen}
              {#if s.detail}<p class="mt-1.5 text-xs break-words whitespace-pre-wrap text-muted">{visibleText(s.detail)}</p>{/if}
              {#if s.images.length > 0}
                <div class="mt-2 grid grid-cols-1 gap-2 @md:grid-cols-2">
                  {#each s.images as image, i (`${image.hash}:${i}`)}<ProofPicture work={item.id} {image} caption={isApprovedPicture(image.alt) ? t("review.proofs.approved") : t("review.proofs.built")} />{/each}
                </div>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if held.length > 0}
    <p class="mt-3 mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("review.held.title")}</p>
    <p class="mb-2 text-sm text-muted">{t("review.held.about")}</p>
    <ul class="divide-y divide-line-soft rounded-xl border border-line">
      {#each held as file (`${file.path}:${file.object}`)}
        <li class="px-3 py-2">
          <div class="flex flex-wrap items-center gap-2">
            <span class="mono min-w-0 grow basis-1/2 text-sm break-all">{visibleText(file.path)}</span>
            <Badge tone={file.accepted_by ? "ok" : "warn"}>{t(heldKeys[file.why])}</Badge>
            {#if !file.accepted_by && accepting !== file.path}
              <Button size="sm" icon="check" aria-label={t("review.held.acceptOf", { file: oneLine(file.path) })} disabled={work.busy || item.status === "running"} onclick={() => (accepting = file.path)}>{t("review.proofs.accept")}</Button>
            {/if}
          </div>
          {#if file.accepted_by}<p class="mt-1 text-xs break-words text-muted">{t("review.proofs.acceptedBy", { who: oneLine(file.accepted_by) })}</p>{/if}
          {#if accepting === file.path}
            <div class="mt-2 flex flex-wrap items-center gap-2 rounded-lg bg-sunken px-3 py-2" role="group" aria-label={t("review.held.acceptOf", { file: oneLine(file.path) })}>
              <p class="min-w-0 flex-1 basis-56 text-sm break-words">{t("review.held.confirm", { file: oneLine(file.path) })}</p>
              <Button size="sm" variant="ghost" onclick={() => (accepting = null)}>{t("common.cancel")}</Button>
              <Button size="sm" icon="check" disabled={work.busy} onclick={() => { accepting = null; void work.acceptFile(item.id, file.path, t("review.held.accepted", { file: oneLine(file.path) })); }}>{t("review.proofs.confirm")}</Button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <p class="mt-3 mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("review.reviews.title")}</p>
  {#if reviews.length === 0}
    <p class="text-sm text-muted">{t("review.reviews.none")}</p>
  {:else}
    <ul class="divide-y divide-line-soft rounded-xl border border-line">
      {#each reviews as { review: r, current }, i (`${r.reviewer}:${r.tree}:${i}`)}
        <li class="px-3 py-2">
          <div class="flex flex-wrap items-center gap-2">
            <Icon name={r.approved ? "check" : "alert"} size={14} />
            <span class="min-w-0 grow basis-1/2 text-sm break-words">{t(r.approved ? "review.reviews.approved" : "review.reviews.changes", { reviewer: oneLine(r.reviewer) })}</span>
            {#if !current}<Badge tone="muted">{t("review.reviews.older")}</Badge>{/if}
            <span class="text-xs text-muted tabular-nums">{ago(r.at, now)}</span>
          </div>
          <p class="mt-1 text-xs break-words text-muted">{oneLine(r.summary)}</p>
          {#if r.findings.length > 0}
            <ul class="mt-1 flex flex-col gap-0.5 text-xs text-muted">
              {#each r.findings as f, j (j)}
                <li class="break-words">{sayFinding(f.severity, f.file, f.line, f.text)}</li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>
