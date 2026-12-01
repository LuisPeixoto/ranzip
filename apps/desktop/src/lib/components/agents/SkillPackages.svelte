<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { type SkillPackagesView, type SkillRecord, errorText, skillApprove, skillPackages } from "../../api.ts";
  import { isNativePackage, processorOf, shortHash } from "../../skills.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Badge, Button, Callout } from "../../ui/index.ts";

  /** The packages one version of a skill needs, and a person's say on them (ADR-0064). */
  let { skill }: { skill: SkillRecord } = $props();

  const packages = $derived(skill.packages ?? []);
  const native = $derived(packages.filter(isNativePackage));
  // Followed by what names the version, not by the object, which every refresh replaces.
  const version = $derived(`${skill.name}@${skill.hash}`);

  let status = $state<SkillPackagesView | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    const [name, hash] = version.split("@");
    status = null;
    error = null;
    skillPackages(name, hash)
      .then((found) => (status = found))
      .catch((e) => (error = errorText(e)));
  });

  async function approve() {
    busy = true;
    error = null;
    try {
      status = await skillApprove(skill.name, skill.hash);
      toast.ok(t("agents.skillPackages.approvedToast", { name: skill.name }));
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const ready = $derived(status !== null && status.approved_by !== null && status.present);
</script>

<section class="mt-3 rounded-xl border border-line" aria-label={t("agents.skillPackages.packagesOf", { name: skill.name })}>
  <div class="flex flex-wrap items-center gap-2 border-b border-line-soft px-3 py-2">
    <h4 class="flex-1 text-sm font-medium">{t("agents.skillPackages.packages")}</h4>
    {#if status}
      {#if ready}
        <Badge tone="ok" dot>{t("agents.skillPackages.approvedBy", { who: status.approved_by ?? "" })}</Badge>
      {:else if status.approved_by !== null}
        <Badge tone="warn" dot>{t("agents.skillPackages.filesMissing")}</Badge>
      {:else}
        <Badge tone="warn" dot>{t("agents.skillPackages.needsApproval")}</Badge>
      {/if}
    {/if}
  </div>
  <div class="overflow-x-auto">
    <table class="w-full text-left text-sm">
      <thead>
        <tr class="border-b border-line-soft bg-panel-2 text-2xs font-semibold tracking-wider text-faint uppercase">
          <th scope="col" class="px-3 py-2">{t("agents.skillPackages.package")}</th>
          <th scope="col" class="px-2 py-2">{t("agents.skillPackages.version")}</th>
          <th scope="col" class="px-2 py-2">{t("agents.skillPackages.runsIn")}</th>
          <th scope="col" class="px-2 py-2 text-right">{t("agents.skillPackages.size")}</th>
          <th scope="col" class="px-3 py-2">{t("agents.skillPackages.sha")}</th>
        </tr>
      </thead>
      <tbody class="divide-y divide-line-soft">
        {#each packages as p (p.url)}
          <tr>
            <td class="mono px-3 py-2 font-medium">{p.name} <span class="font-normal text-faint">{p.ecosystem}</span></td>
            <td class="tnum px-2 py-2">{p.version}</td>
            <td class="px-2 py-2">
              {#if isNativePackage(p)}
                <Badge tone="warn" variant="outline">{t("agents.skillPackages.containerOnly")}</Badge>
                {#if processorOf(p.url)}<span class="ml-1.5 text-2xs text-muted">{processorOf(p.url)}</span>{/if}
              {:else}
                <Badge tone="muted" variant="outline">{t("agents.skillPackages.sandbox")}</Badge>
              {/if}
            </td>
            <td class="tnum px-2 py-2 text-right">{fmt.bytes(p.size)}</td>
            <td class="mono px-3 py-2 text-xs text-muted" title={p.sha256}>{shortHash(p.sha256)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="flex flex-col gap-2 px-3 py-2.5">
    {#if native.length}
      <Callout tone="warn" title={t("agents.skillPackages.nativeTitle", { name: native[0].name })}>{t("agents.skillPackages.nativeText")}</Callout>
    {/if}
    {#if error}<Callout tone="err" title={t("agents.agentSkills.thatDidNotWork")}>{error}</Callout>{/if}
    {#if status && !ready}
      <p class="text-sm text-muted">{t("agents.skillPackages.nothingBefore")}</p>
      <div class="flex justify-end">
        <Button size="sm" variant="primary" icon="check" loading={busy} onclick={approve}>
          {status.approved_by !== null ? t("agents.skillPackages.fetchAgain") : t("agents.skillPackages.approve")}
        </Button>
      </div>
    {/if}
  </div>
</section>
