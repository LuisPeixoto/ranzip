<script lang="ts">
  import { fmt, t as tr } from "../../i18n/index.ts";
  import type { Day, Repeat, RepeatSpec } from "../../api.ts";
  import { type RepeatMode, repeatMode, repeatOf } from "../../project.ts";
  import { DAYS, dayName } from "../../workflow.ts";
  import { Field, Input, KeyValue, Segmented, Select } from "../../ui/index.ts";

  /** When a task comes back. `stored` is what the task has now, with its next time and what was missed. */
  let { value = $bindable(null), stored }: { value?: RepeatSpec | null; stored: Repeat | null } = $props();

  const mode = $derived(repeatMode(value));
  const time = $derived(value?.when.type === "daily" ? (value.when.times[0] ?? "09:00") : "09:00");
  const day = $derived<Day>(value?.when.type === "daily" && value.when.days.length === 1 ? value.when.days[0] : "mon");
  const expr = $derived(value?.when.type === "cron" ? value.when.expr : "");

  const set = (next: RepeatMode, change: { time?: string; day?: Day; expr?: string } = {}) =>
    (value = repeatOf(next, { time, day, expr, timezone: value?.timezone ?? null, ...change }));
</script>

<fieldset class="flex flex-col gap-3 border-t border-line-soft pt-3">
  <legend class="mb-1.5 text-sm font-medium">{tr("projects.repeat.repeats")}</legend>
  <Segmented
    label={tr("projects.repeat.repeats")}
    bind:value={() => mode, (next) => set(next as RepeatMode)}
    options={[
      { value: "never", label: tr("projects.repeat.never") },
      { value: "daily", label: tr("projects.repeat.daily") },
      { value: "weekdays", label: tr("projects.repeat.weekdays") },
      { value: "weekly", label: tr("projects.repeat.weekly") },
      { value: "cron", label: tr("projects.repeat.cron") },
    ]}
  />
  {#if mode !== "never"}
    {#if mode === "cron"}
      <Field label={tr("projects.repeat.expression")} hint={tr("projects.repeat.fiveFields")}>
        {#snippet children(f)}<Input id={f.id} mono value={expr} placeholder="0 9 * * 1" oninput={(e) => set("cron", { expr: e.currentTarget.value })} />{/snippet}
      </Field>
    {:else}
      <div class="grid grid-cols-2 gap-3">
        {#if mode === "weekly"}
          <Field label={tr("projects.repeat.on")}>
            {#snippet children(f)}
              <Select id={f.id} value={day} onchange={(e) => set("weekly", { day: e.currentTarget.value as Day })}>
                {#each DAYS as d (d)}<option value={d}>{dayName(d)}</option>{/each}
              </Select>
            {/snippet}
          </Field>
        {/if}
        <Field label={tr("projects.repeat.at")}>
          {#snippet children(f)}<Input id={f.id} type="time" value={time} oninput={(e) => e.currentTarget.value && set(mode, { time: e.currentTarget.value })} />{/snippet}
        </Field>
      </div>
    {/if}
    <Field label={tr("projects.repeat.timeZone")} hint={tr("projects.repeat.emptyThisComputer")}>
      {#snippet children(f)}<Input id={f.id} value={value?.timezone ?? ""} placeholder={tr("projects.repeat.exampleZone")} oninput={(e) => value && (value = { ...value, timezone: e.currentTarget.value.trim() || null })} />{/snippet}
    </Field>
    <p class="text-xs text-muted">{tr("projects.repeat.whenItComes")}</p>
    {#if stored}
      <KeyValue items={[{ key: tr("projects.repeat.next"), value: fmt.stamp(stored.next_at) }, { key: tr("projects.repeat.missed"), value: stored.missed }]} />
    {/if}
  {/if}
</fieldset>
