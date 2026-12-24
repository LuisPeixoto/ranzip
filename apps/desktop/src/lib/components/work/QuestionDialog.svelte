<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import type { WorkDecision } from "../../api.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { shortHash } from "../../plan.ts";
  import { oneLine } from "../../work.ts";
  import { Button, Field, Modal, Textarea } from "../../ui/index.ts";
  import { onChange } from "../../ui/onOpen.svelte.ts";

  /** A question the work asked. Only a person answers it, and the answer is bound to the fingerprint of the question that was shown:
   * the same dialog opens from the Inbox. */
  let {
    open = $bindable(false),
    id,
    title,
    question,
  }: { open?: boolean; id: string; title: string; question: WorkDecision | null } = $props();

  let chosen = $state<string | null>(null);
  let own = $state("");
  // Each question starts with nothing chosen. The screen behind reads the work again every few seconds, so follow the question's
  // fingerprint, never the object.
  onChange(
    () => (question ? `${id}:${question.hash}` : null),
    () => {
      chosen = null;
      own = "";
    },
  );
  const answer = $derived((own.trim() || chosen || "").trim());

  async function give() {
    if (!question || !answer) return;
    const ok = await work.answer(id, question.id, question.hash, answer, t("work.question.answered"));
    if (ok) open = false;
  }
</script>

<Modal bind:open title={t("work.question.title", { title: oneLine(title) })} icon="message">
  {#if question}
    <div class="flex flex-col gap-3.5">
      <p class="text-sm text-muted">{t("work.question.asked", { round: question.round })}</p>
      <div class="rounded-xl border border-line bg-panel p-3">
        <p class="mb-1 text-xs text-muted">{t("work.question.theQuestion")}</p>
        <p class="break-words whitespace-pre-line">{oneLine(question.question)}</p>
      </div>
      {#if question.options.length > 0}
        <div class="flex flex-col gap-2" role="radiogroup" aria-label={t("work.question.options")}>
          {#each question.options as option (option)}
            <label class="flex cursor-pointer items-center gap-2.5 text-base">
              <input type="radio" name="work-option" class="size-4 accent-accent" checked={chosen === option} onchange={() => (chosen = option)} />
              <span class="min-w-0 break-words">{oneLine(option)}</span>
            </label>
          {/each}
        </div>
      {/if}
      {#if question.options.length === 0}
        <Field label={t("work.question.yourAnswer")}>
          {#snippet children({ id: fieldId, describedby })}
            <Textarea id={fieldId} aria-describedby={describedby} rows={2} bind:value={own} />
          {/snippet}
        </Field>
      {/if}
      <p class="mono text-xs text-faint">{t("work.question.fingerprint", { hash: shortHash(question.hash) })}</p>
    </div>
  {/if}
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("work.notNow")}</Button>
    <Button variant="primary" icon="check" disabled={!answer || work.busy} onclick={give}>{t("work.answer")}</Button>
  {/snippet}
</Modal>
