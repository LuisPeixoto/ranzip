<script lang="ts">
  import { type Exception } from "../../../access.ts";
  import type { CatalogTool, Outcome } from "../../../api.ts";
  import { t } from "../../../i18n/index.ts";
  import { Badge, Checkbox, Select, type UiTone } from "../../../ui/index.ts";

  /** One tool of the editor: whether the agent has it, what happens when it calls it, and the exception set on it. */
  let {
    tool,
    name = tool.id,
    given,
    locked = false,
    outcome,
    why = null,
    exception,
    by = null,
    ontoggle,
    onexception,
  }: {
    tool: CatalogTool;
    name?: string;
    given: boolean;
    locked?: boolean;
    outcome?: Outcome;
    why?: string | null;
    exception: Exception;
    by?: string | null;
    ontoggle: (on: boolean) => void;
    onexception: (value: Exception) => void;
  } = $props();

  const outcomes: Record<Outcome, { label: string; tone: UiTone }> = {
    runs: { label: t("access.tool.runs"), tone: "ok" },
    asks: { label: t("access.tool.asks"), tone: "warn" },
    proposes: { label: t("access.tool.proposes"), tone: "info" },
    off: { label: t("access.tool.off"), tone: "muted" },
    blocked: { label: t("access.tool.blocked"), tone: "err" },
  };
</script>

<div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 border-t border-line-soft py-2">
  <div class="min-w-0 flex-1 basis-52">
    <Checkbox checked={given} disabled={locked} title={locked ? t("access.builtin.givenElsewhere") : undefined} onchange={(e) => ontoggle((e.target as HTMLInputElement).checked)}>
      <span class="font-mono text-sm break-all">{name}</span>
    </Checkbox>
    <p class="truncate pl-6.5 text-xs text-muted" title={tool.description}>{tool.description}</p>
  </div>
  {#if tool.person_only}<Badge>{t("access.tool.personOnly")}</Badge>{/if}
  <Badge>{tool.read_only ? t("access.tool.reads") : t("access.tool.changes")}</Badge>
  {#if given && outcome}<span title={why ?? undefined}><Badge tone={outcomes[outcome].tone}>{outcomes[outcome].label}</Badge></span>{/if}
  {#if given}
    <Select class="w-44" aria-label={t("access.tool.exceptionFor", { name })} title={by ? t("access.tool.fromPattern", { pattern: by }) : undefined} value={exception} onchange={(e) => onexception((e.target as HTMLSelectElement).value as Exception)}>
      <option value="level">{t("access.tool.asTheLevel")}</option>
      <option value="allow">{t("access.tool.alwaysAllow")}</option>
      <option value="ask">{t("access.tool.alwaysAsk")}</option>
      <option value="never">{t("access.tool.never")}</option>
    </Select>
  {:else}
    <span class="w-44 max-sm:hidden"></span>
  {/if}
</div>
