<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { parseNumber, numberField } from "../../numbers.ts";
  import { type AutonomyLevel, type WorkerKind, type WorkerView, errorText, workerEdit, workerHire } from "../../api.ts";
  import { usdToMicros } from "../../project.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { workforce } from "../../stores/workforce.svelte.ts";
  import { AutonomyDial, Button, Checkbox, Field, Input, Modal, Segmented, Select } from "../../ui/index.ts";
  import { levelIndex, levelsUnder, money } from "../../workforce.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** Makes an agent a worker, or (with `worker`) changes where it is in the organisation. */
  let { open = $bindable(false), worker = null }: { open?: boolean; worker?: WorkerView | null } = $props();

  let agent = $state("");
  let kind = $state<WorkerKind>("agent");
  let role = $state("");
  let department = $state("");
  let reportsTo = $state("");
  let manager = $state(false);
  let level = $state<AutonomyLevel>("ask");
  let budget = $state("");
  let hours = $state("2");
  let busy = $state(false);

  const overview = $derived(workforce.overview);
  const workers = $derived(overview?.workers ?? []);
  // An agent that is not a worker yet, and not archived.
  const taken = (slug: string) => workers.some((w) => w.worker.agent === slug);
  const free = $derived(workforce.agents.filter((a) => !a.archived && !taken(a.slug)));
  const freeTeams = $derived(workforce.teams.filter((x) => !taken(x.team.slug)));
  const isTeam = $derived((worker?.worker.kind ?? kind) === "team");
  // Whoever it could report to: not itself, and nobody who answers to it (that would be a loop).
  const below = $derived.by(() => {
    const out = new Set<string>();
    if (!worker) return out;
    const walk = (slug: string) => {
      for (const w of workers.filter((x) => x.worker.reports_to === slug)) {
        if (out.has(w.worker.agent)) continue;
        out.add(w.worker.agent);
        walk(w.worker.agent);
      }
    };
    walk(worker.worker.agent);
    return out;
  });
  // Nobody answers to a team.
  const bosses = $derived(workers.filter((w) => w.worker.kind !== "team" && w.worker.agent !== worker?.worker.agent && !below.has(w.worker.agent)));
  const boss = $derived(workers.find((w) => w.worker.agent === reportsTo) ?? null);
  const top = $derived(levelsUnder(boss?.worker.autonomy ?? null).at(-1) ?? "full");
  const cap = $derived(boss?.worker.weekly_budget_micros ?? null);
  const money_ = $derived(usdToMicros(budget));
  const budgetError = $derived(
    money_ === undefined ? t("workforce.hireWorkerModal.writeAnAmountIn") : cap !== null && money_ === null ? t("workforce.hireWorkerModal.hasAWeeklyBudget", { name: boss?.name, budget: money(cap) }) : cap !== null && money_ !== null && money_ > cap ? t("workforce.hireWorkerModal.upToTheBudget", { budget: money(cap), name: boss?.name }) : null,
  );
  const time = $derived(parseNumber(hours) ?? Number.NaN);
  const timeError = $derived(!Number.isFinite(time) || time < 1 / 60 || time > 24 ? t("workforce.hireWorkerModal.between1MinuteAnd") : null);
  const valid = $derived((worker !== null || agent !== "") && role.trim() !== "" && department !== "" && !budgetError && !timeError);

  onOpen(
    () => open,
    () => {
      void workforce.loadAgents();
      const w = worker?.worker;
      agent = w?.agent ?? "";
      kind = w?.kind ?? "agent";
      role = w?.role ?? "";
      department = w?.department ?? overview?.settings.departments[0]?.slug ?? "";
      reportsTo = w?.reports_to ?? "";
      manager = w?.manager ?? false;
      level = w?.autonomy ?? overview?.settings.default_level ?? "ask";
      budget = w?.weekly_budget_micros ? numberField(w.weekly_budget_micros / 1_000_000) : "";
      hours = w ? numberField(w.task_time_ms / 3_600_000) : "2";
    },
  );

  // A worker cannot be freer than who it reports to, so the level follows when the manager is chosen.
  $effect(() => {
    if (levelIndex(level) > levelIndex(top)) level = top;
  });

  async function save() {
    if (!valid || busy) return;
    busy = true;
    try {
      const task_time_ms = Math.round(time * 3_600_000);
      if (worker) {
        await workerEdit(worker.worker.agent, {
          role: role.trim(),
          department,
          reports_to: reportsTo || null,
          manager: manager && !isTeam,
          autonomy: level,
          weekly_budget_micros: money_ ?? null,
          task_time_ms,
          still_ask: worker.worker.still_ask,
          schedule_enabled: worker.worker.schedule.enabled,
          rank: worker.worker.rank ?? null,
          class: worker.worker.class ?? null,
          model: worker.worker.model ?? null,
        });
        toast.ok(t("common.saved"));
      } else {
        await workerHire({ agent, kind, role: role.trim(), department, reports_to: reportsTo || null, manager: manager && !isTeam, autonomy: level, weekly_budget_micros: money_ ?? null, task_time_ms, still_ask: [] });
        const hired = kind === "team" ? workforce.teams.find((x) => x.team.slug === agent)?.team.name : workforce.agentOf(agent)?.name;
        toast.ok(t("workforce.hireWorkerModal.wasHired", { agent: hired ?? agent }));
      }
      open = false;
      await Promise.all([workforce.refresh(), workforce.refreshDetail()]);
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title={worker ? t("workforce.hireWorkerModal.editWorker") : t("workforce.hireWorkerModal.hireAWorker")} icon="users" size="md">
  <p class="mb-4 text-sm text-muted">{worker ? t("workforce.hireWorkerModal.whereItIsIn") : t("workforce.hireWorkerModal.giveAnAgentA")}</p>
  <div class="flex flex-col gap-4">
    {#if !worker}
      <Segmented label={t("workforce.hireWorkerModal.whatToHire")} bind:value={() => kind, (v) => { kind = v as WorkerKind; agent = ""; }} options={[{ value: "agent", label: t("common.agent") }, { value: "team", label: t("workflow.team") }]} />
    {/if}
    {#if !worker && kind === "team"}
      <Field label={t("workflow.team")} hint={t("workforce.hireWorkerModal.aTeamsRunsAreHeld")} required>
        {#snippet children(f)}
          <Select id={f.id} bind:value={agent}>
            <option value="">{t("workforce.hireWorkerModal.chooseATeam")}</option>
            {#each freeTeams as x (x.team.slug)}<option value={x.team.slug}>{x.team.name}</option>{/each}
          </Select>
        {/snippet}
      </Field>
    {:else if !worker}
      <Field label={t("common.agent")} hint={free.length === 0 ? t("workforce.hireWorkerModal.everyAgentIsAlready") : t("workforce.hireWorkerModal.anyAgentThatIs")} required>
        {#snippet children(f)}
          <Select id={f.id} bind:value={agent}>
            <option value="">{t("workforce.hireWorkerModal.chooseAnAgent")}</option>
            {#each free as a (a.slug)}<option value={a.slug}>{a.emoji} {a.name}</option>{/each}
          </Select>
        {/snippet}
      </Field>
    {/if}
    <div class="grid grid-cols-2 gap-3">
      <Field label={t("workforce.hireWorkerModal.role")} required>
        {#snippet children(f)}<Input id={f.id} bind:value={role} maxlength={60} placeholder={t("workforce.hireWorkerModal.engineeringLead")} />{/snippet}
      </Field>
      <Field label={t("workforce.hireWorkerModal.department")} required>
        {#snippet children(f)}
          <Select id={f.id} bind:value={department}>
            {#each overview?.settings.departments ?? [] as d (d.slug)}<option value={d.slug}>{d.name}</option>{/each}
          </Select>
        {/snippet}
      </Field>
    </div>
    <Field label={t("workforce.hireWorkerModal.reportsTo")} hint={t("workforce.hireWorkerModal.everyChainEndsAt")}>
      {#snippet children(f)}
        <Select id={f.id} bind:value={reportsTo}>
          <option value="">{t("common.you")}</option>
          {#each bosses as b (b.worker.agent)}<option value={b.worker.agent}>{b.name} · {b.worker.role}</option>{/each}
        </Select>
      {/snippet}
    </Field>
    {#if !isTeam}
      <Checkbox bind:checked={manager} description={t("workforce.hireWorkerModal.itCanPlanThe")}>{t("workforce.hireWorkerModal.aVirtualManager")}</Checkbox>
    {/if}
    <Field label={t("common.autonomy")} hint={boss ? t("workforce.hireWorkerModal.upToAWorker", { top, name: boss.name }) : t("workforce.hireWorkerModal.howMuchItMay")}>
      {#snippet children()}<AutonomyDial bind:level max={top} label={t("common.autonomy")} />{/snippet}
    </Field>
    <div class="grid grid-cols-2 gap-3">
      <Field label={t("common.budgetPerWeek")} hint={cap !== null ? t("workforce.hireWorkerModal.upToS", { budget: money(cap), name: boss?.name }) : t("workforce.hireWorkerModal.emptyMeansNoLimit")} error={budgetError}>
        {#snippet children(f)}<Input id={f.id} bind:value={budget} icon="dollar" inputmode="decimal" placeholder="25" invalid={f.invalid} />{/snippet}
      </Field>
      <Field label={t("workforce.hireWorkerModal.timePerTask")} hint={t("workforce.hireWorkerModal.hoursOfWorkNot")} error={timeError}>
        {#snippet children(f)}<Input id={f.id} bind:value={hours} inputmode="decimal" invalid={f.invalid} />{/snippet}
      </Field>
    </div>
  </div>
  {#snippet footer()}
    <Button disabled={busy} onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon={worker ? "check" : "plus"} disabled={!valid || busy} onclick={() => void save()}>{worker ? t("common.save") : t("workforce.hireWorkerModal.hire")}</Button>
  {/snippet}
</Modal>
