<script lang="ts">
  import { t as tr } from "../../i18n/index.ts";
  import { type Project, type TaskState, errorText, projectSetLanes } from "../../api.ts";
  import { LANES, boardLanes } from "../../project.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, IconButton, Input, Modal, Select } from "../../ui/index.ts";

  /** The columns of a project's board: their names, order and what each counts as. The core checks them. */
  let { open = $bindable(false), project, onsaved }: { open?: boolean; project: Project; onsaved: () => void } = $props();

  type Row = { key: number; id: string | null; name: string; counts_as: TaskState };
  const MAX = 12;
  let rows = $state<Row[]>([]);
  let next = 0;
  let busy = $state(false);
  let wasOpen = false;

  // Filled once each time it opens: the board is read again every few seconds and must not undo what is being typed.
  $effect(() => {
    if (open && !wasOpen) rows = boardLanes(project).map((l) => ({ key: next++, id: l.id, name: l.name, counts_as: l.counts_as }));
    wasOpen = open;
  });

  const complete = $derived(LANES.every((s) => rows.some((r) => r.counts_as === s.id)));
  const valid = $derived(complete && rows.every((r) => r.name.trim() !== ""));

  function shift(index: number, by: -1 | 1) {
    const other = index + by;
    if (other < 0 || other >= rows.length) return;
    [rows[index], rows[other]] = [rows[other], rows[index]];
  }

  async function save() {
    if (!valid || busy) return;
    busy = true;
    try {
      await projectSetLanes(project.key, rows.map(({ id, name, counts_as }) => ({ id, name: name.trim(), counts_as })));
      open = false;
      onsaved();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title={tr("projects.lanesModal.lanes")} icon="sliders" size="md">
  <p class="mb-4 text-sm text-muted">{tr("projects.lanesModal.theColumnsOfThis")}</p>
  <ul class="flex flex-col gap-2">
    {#each rows as row, index (row.key)}
      <li class="flex items-center gap-2">
        <IconButton label={tr("projects.lanesModal.moveUp", { name: row.name })} icon="chevron-up" size="sm" disabled={index === 0} onclick={() => shift(index, -1)} />
        <IconButton label={tr("projects.lanesModal.moveDown", { name: row.name })} icon="chevron-down" size="sm" disabled={index === rows.length - 1} onclick={() => shift(index, 1)} />
        <Input class="min-w-0 flex-1" aria-label={tr("projects.lanesModal.nameOfLane", { number: index + 1 })} bind:value={row.name} maxlength={40} />
        <Select class="w-42" aria-label={tr("projects.lanesModal.countsAs", { name: row.name })} bind:value={row.counts_as}>
          {#each LANES as state (state.id)}<option value={state.id}>{state.name}</option>{/each}
        </Select>
        <IconButton label={tr("projects.lanesModal.remove", { name: row.name })} icon="trash" size="sm" onclick={() => rows.splice(index, 1)} />
      </li>
    {/each}
  </ul>
  <div class="mt-3 flex justify-center">
    <Button variant="ghost" size="sm" icon="plus" disabled={rows.length >= MAX} onclick={() => rows.push({ key: next++, id: null, name: "", counts_as: "backlog" })}>{tr("projects.lanesModal.addALane")}</Button>
  </div>
  <p class="mt-3 text-xs text-muted">{tr("projects.lanesModal.whatALaneCounts")}</p>
  {#if !complete}<p class="mt-2 text-xs text-warn" role="alert">{tr("projects.lanesModal.eachStateNeeds")}</p>{/if}
  {#snippet footer()}
    <Button disabled={busy} onclick={() => (open = false)}>{tr("common.cancel")}</Button>
    <Button variant="primary" disabled={!valid || busy} onclick={() => void save()}>{tr("projects.lanesModal.save")}</Button>
  {/snippet}
</Modal>
