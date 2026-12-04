<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { shortPicture } from "../../agentFile.ts";
  import { type TeamVersion, errorText, teamExport, teamRollback, teamVersions } from "../../api.ts";
  import { ago } from "../../format.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, DiffView, VersionTimeline } from "../../ui/index.ts";

  /** The history of a team: what changed in each version, and a way back (design: VersionTimeline, DiffView). */
  let { slug, current }: { slug: string; current: number } = $props();

  let versions = $state<TeamVersion[]>([]);
  let picked = $state<number | null>(null);
  let before = $state("");
  let after = $state("");
  let busy = $state<number | null>(null);
  let error = $state<string | null>(null);

  const items = $derived(
    versions.map((v) => ({
      version: v.team.version,
      hash: "",
      note: v.note,
      at: `${fmt.stamp(v.created_at)} · ${ago(v.created_at)}`,
      current: v.team.version === current,
    })),
  );
  const older = $derived(versions[versions.findIndex((v) => v.team.version === picked) + 1]);

  $effect(() => {
    void current;
    const team = slug;
    teamVersions(team).then(
      (found) => {
        if (team !== slug) return;
        versions = found;
        if (picked === null || !found.some((v) => v.team.version === picked)) picked = found[0]?.team.version ?? null;
        error = null;
      },
      (e) => (error = errorText(e)),
    );
  });

  $effect(() => {
    const at = picked;
    const was = older?.team.version;
    if (at === null) return;
    void Promise.all([teamExport(slug, at), was ? teamExport(slug, was) : Promise.resolve("")]).then(
      ([now, then]) => {
        if (picked === at) [after, before] = [now, then];
      },
      (e) => (error = errorText(e)),
    );
  });

  async function restore(version: number) {
    busy = version;
    try {
      const made = await teamRollback(slug, version);
      toast.ok(t("agents.teamVersions.restored", { slug, version: made.team.version, from: version }));
      picked = null;
      await agents.refresh();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = null;
    }
  }
</script>

<section class="mt-8" aria-labelledby="team-versions-title">
  <h2 id="team-versions-title" class="mb-3 text-lg font-semibold">{t("agents.teamVersions.title")}</h2>
  {#if error}<Callout tone="err">{error}</Callout>{/if}
  <div class="grid gap-4 md:grid-cols-[18rem_minmax(0,1fr)]">
    <VersionTimeline {items} selected={picked} onselect={(v) => (picked = v)}>
      {#snippet actions(item)}
        {#if !item.current}<Button size="sm" icon="undo" loading={busy === item.version} onclick={() => restore(item.version)} aria-label={t("agents.teamVersions.restoreLabel", { version: item.version })}>{t("agents.teamVersions.restore")}</Button>{/if}
      {/snippet}
    </VersionTimeline>
    {#if picked !== null}
      {#if older}
        <DiffView before={shortPicture(before)} after={shortPicture(after)} beforeLabel={`v${older.team.version}`} afterLabel={`v${picked}`} />
      {:else}
        <Callout tone="muted" title={t("agents.teamVersions.changed", { version: picked })}>{t("agents.teamVersions.first")}</Callout>
      {/if}
    {/if}
  </div>
</section>
