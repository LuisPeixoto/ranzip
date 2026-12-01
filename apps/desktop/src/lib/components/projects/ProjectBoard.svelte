<script lang="ts">
  import type { TaskView } from "../../api.ts";
  import { type BoardLane, PRIORITY, byLane, cardStatus, dueLabel, linkLabel } from "../../project.ts";
  import { projects } from "../../stores/projects.svelte.ts";
  import { AvatarStack, TaskBoard, TaskCard } from "../../ui/index.ts";
  import WhoAvatar from "./WhoAvatar.svelte";

  /** The board: a card per task in the project's lanes. A drop says which lane and place; the rules (a run starting, a run stopping) are Rust's. */
  let {
    lanes,
    views,
    manager,
    today,
    onopen,
    onadd,
  }: { lanes: BoardLane[]; views: TaskView[]; manager: string | null; today: string; onopen: (key: string) => void; onadd: (lane: string) => void } = $props();

  const items = $derived.by(() => {
    const grouped = byLane(views, lanes);
    return lanes.flatMap((lane) => grouped[lane.id].map((view) => ({ id: view.task.key, lane: lane.id, label: view.task.key, view })));
  });

  function drop(key: string, laneId: string, index: number) {
    const lane = lanes.find((l) => l.id === laneId);
    if (lane) void projects.move(key, lane.counts_as, index, null, false, lane.id);
  }
</script>

<TaskBoard
  {lanes}
  {items}
  onopen={(item) => onopen(item.id)}
  {onadd}
  onmove={(item, lane, index) => drop(item.id, lane, index)}
>
  {#snippet card(item, dragging, open)}
    {@const task = item.view.task}
    {@const pr = task.links.map((l) => linkLabel(l.url, l.title)).find((l) => l.kind === "pr")}
    <TaskCard
      taskKey={task.key}
      title={task.title}
      priority={PRIORITY[task.priority]}
      due={task.state === "done" ? null : dueLabel(task.due, today)}
      progress={task.state === "in_progress" ? task.progress : null}
      deps={task.depends_on.length}
      deliverables={task.state === "done" ? task.deliverables.length : 0}
      pull={pr?.text ?? null}
      status={cardStatus(item.view, manager, projects.agentName)}
      {dragging}
      selected={projects.taskKey === task.key}
      onopen={open}
    >
      {#snippet assignees()}
        {#if task.assignee}<AvatarStack><WhoAvatar who={task.assignee} /></AvatarStack>{/if}
      {/snippet}
    </TaskCard>
  {/snippet}
</TaskBoard>
