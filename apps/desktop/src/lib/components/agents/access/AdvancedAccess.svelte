<script lang="ts">
  import { untrack } from "svelte";

  import { fromLines, toLines } from "../../../access.ts";
  import type { AccessReview, AgentSpec } from "../../../api.ts";
  import { t } from "../../../i18n/index.ts";
  import { Button, Card, Field, Textarea } from "../../../ui/index.ts";
  import { explain } from "./problems.ts";

  let { spec, review, onchange }: { spec: AgentSpec; review: AccessReview | null; onchange: (next: AgentSpec) => void } = $props();

  let open = $state(false);
  let text = $state(untrack(() => ({ tools: toLines(spec.tools), access: toLines(spec.access) })));

  // The boxes follow changes made above them, and keep what is being typed (an empty line included).
  $effect(() => {
    for (const list of ["tools", "access"] as const) {
      const now = spec[list];
      untrack(() => {
        if (fromLines(text[list]).join("\n") !== now.join("\n")) text[list] = toLines(now);
      });
    }
  });

  const type = (list: "tools" | "access", value: string) => {
    text[list] = value;
    onchange({ ...spec, [list]: fromLines(value) });
  };
  const wrong = (list: "tools" | "access") => (review?.problems ?? []).filter((p) => p.list === list);
</script>

<Card title={t("access.advanced.title")} icon="code">
  {#snippet actions()}
    <Button variant="ghost" size="sm" iconRight={open ? "chevron-up" : "chevron-down"} aria-expanded={open} onclick={() => (open = !open)}>{open ? t("access.advanced.hide") : t("access.advanced.show")}</Button>
  {/snippet}
  <p class="text-sm text-muted">{t("access.advanced.intro")}</p>
  {#if open}
    <div class="mt-3 space-y-4">
      {#each ["tools", "access"] as const as list (list)}
        <div class="space-y-1">
          <Field label={list === "tools" ? t("agents.agentDefinition.tools") : t("agents.agentDefinition.access")} hint={list === "tools" ? t("agents.agentDefinition.onePerLineA") : t("agents.agentDefinition.onePerLineHttp")}>
            {#snippet children(f)}<Textarea id={f.id} rows={5} mono value={text[list]} oninput={(e) => type(list, (e.target as HTMLTextAreaElement).value)} />{/snippet}
          </Field>
          {#each wrong(list) as p (p.entry)}<p class="text-xs text-warn"><span class="font-mono">{p.entry}</span>: {explain(p)}</p>{/each}
        </div>
      {/each}
    </div>
  {/if}
</Card>
