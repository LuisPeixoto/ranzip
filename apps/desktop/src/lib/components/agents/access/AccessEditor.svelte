<script lang="ts">
  import { untrack } from "svelte";

  import { PERMISSION_LEVELS, type PermissionLevel, levelOf, withLevel, without } from "../../../access.ts";
  import { type AccessOptions, type AccessReview, type AgentSpec, agentAccessOptions, agentAccessReview, errorText } from "../../../api.ts";
  import { t } from "../../../i18n/index.ts";
  import { AutonomyDial, Button, Callout, Card, Skeleton } from "../../../ui/index.ts";
  import AccessSummary from "./AccessSummary.svelte";
  import AdvancedAccess from "./AdvancedAccess.svelte";
  import BuiltinAccess from "./BuiltinAccess.svelte";
  import McpAccess from "./McpAccess.svelte";
  import ResourceAccess from "./ResourceAccess.svelte";
  import { explain } from "./problems.ts";

  /** What an agent may do, chosen rather than typed (design system: ScreenAgentAccess). */
  let { spec, onchange }: { spec: AgentSpec; onchange: (next: AgentSpec) => void } = $props();

  const LEVELS: Record<PermissionLevel, { label: string; blurb: string }> = {
    suggest: { label: t("access.level.suggest"), blurb: t("access.level.suggestBlurb") },
    careful: { label: t("access.level.careful"), blurb: t("access.level.carefulBlurb") },
    read_freely: { label: t("access.level.readFreely"), blurb: t("access.level.readFreelyBlurb") },
    trusted: { label: t("access.level.trusted"), blurb: t("access.level.trustedBlurb") },
  };
  const levels = PERMISSION_LEVELS.map((id) => ({ id, ...LEVELS[id] }));

  let options = $state<AccessOptions | null>(null);
  let review = $state<AccessReview | null>(null);
  let failed = $state<string | null>(null);

  async function load() {
    failed = null;
    try {
      options = await agentAccessOptions();
    } catch (e) {
      failed = errorText(e);
    }
  }
  $effect(() => untrack(() => void load()));

  // The draft is reviewed shortly after what it may do changes; an answer for an older draft is dropped.
  const wanted = $derived(JSON.stringify([spec.tools, spec.access, spec.permissions ?? null, spec.skills]));
  let asked = 0;
  $effect(() => {
    void wanted;
    void options;
    const timer = setTimeout(async () => {
      const mine = ++asked;
      try {
        const answer = await agentAccessReview($state.snapshot(spec) as AgentSpec);
        if (mine === asked) review = answer;
      } catch (e) {
        if (mine === asked) failed = errorText(e);
      }
    }, 200);
    return () => clearTimeout(timer);
  });
</script>

<Card title={t("access.level.title")} icon="shield">
  <div class="space-y-2.5">
    <AutonomyDial {levels} level={levelOf(spec)} label={t("access.level.title")} onchange={(level) => onchange(withLevel(spec, level))} />
    <p class="text-sm text-muted">{LEVELS[levelOf(spec)].blurb} {t("access.level.neverAdds")}</p>
  </div>
</Card>

{#if failed}
  <Callout tone="err">
    {failed}
    {#snippet actions()}<Button size="sm" icon="refresh" onclick={load}>{t("access.retry")}</Button>{/snippet}
  </Callout>
{/if}

{#if options}
  {#if review}
    <AccessSummary {spec} {options} {review} />
    {#if review.problems.length}
      <Callout tone="warn" title={t("access.problems.title", { count: review.problems.length })}>
        <ul class="space-y-1.5">
          {#each review.problems as p (p.list + p.entry)}
            <li class="flex flex-wrap items-center gap-x-3 gap-y-1">
              <span class="font-mono text-sm break-all">{p.entry}</span>
              <span class="min-w-0 flex-1 basis-48 text-sm text-muted">{explain(p)}</span>
              <Button size="sm" onclick={() => onchange(without(spec, p.list, p.entry))}>{t("common.remove")}</Button>
            </li>
          {/each}
        </ul>
      </Callout>
    {/if}
  {/if}
  <McpAccess {spec} {options} {review} {onchange} />
  <BuiltinAccess {spec} {options} {review} {onchange} />
  <ResourceAccess {spec} {options} {onchange} />
{:else if !failed}
  <Skeleton class="h-40 w-full" />
{/if}
<AdvancedAccess {spec} {review} {onchange} />
