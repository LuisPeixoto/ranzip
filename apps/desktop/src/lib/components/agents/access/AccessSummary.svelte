<script lang="ts">
  import { folders, resources, serverState } from "../../../access.ts";
  import type { AccessOptions, AccessReview, AgentSpec, Outcome } from "../../../api.ts";
  import { fmt, t } from "../../../i18n/index.ts";
  import { Callout } from "../../../ui/index.ts";

  /** What the draft amounts to, in sentences built from what the policy answers for it. */
  let { spec, options, review }: { spec: AgentSpec; options: AccessOptions; review: AccessReview } = $props();

  const count = (outcome: Outcome) => review.tools.filter((o) => o.outcome === outcome).length;
  const parts = $derived(
    (
      [
        ["runs", "access.summary.runs"],
        ["asks", "access.summary.asks"],
        ["proposes", "access.summary.proposes"],
        ["off", "access.summary.off"],
        ["blocked", "access.summary.blocked"],
      ] as const
    )
      .filter(([outcome]) => count(outcome) > 0)
      .map(([outcome, key]) => t(key, { count: count(outcome) })),
  );
  const servers = $derived(options.catalog.servers.filter((s) => serverState(spec, s.name, s.tools.map((tool) => tool.id)) !== "none").map((s) => s.name));
  const sites = $derived(resources(spec, "http").map((r) => r.name));
  const dirs = $derived(folders(spec).map((f) => f.pattern));
</script>

<Callout tone="accent" title={t("access.summary.title")}>
  <p>{review.tools.length ? t("access.summary.tools", { count: review.tools.length, parts: fmt.list(parts) }) : t("access.summary.nothing")}</p>
  {#if servers.length}<p>{t("access.summary.servers", { names: fmt.list(servers) })}</p>{/if}
  {#if sites.length}<p class="break-words">{t("access.summary.sites", { names: fmt.list(sites) })}</p>{/if}
  {#if dirs.length}<p class="break-words">{t("access.summary.folders", { names: fmt.list(dirs) })}</p>{/if}
</Callout>
