<script lang="ts">
  import { type Key, fmt, t as tr } from "../i18n/index.ts";
  import { parseNumber } from "../numbers.ts";
  import Rich from "../i18n/Rich.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onDestroy, onMount, untrack } from "svelte";
  import { type AgentDetail, type RunEstimate, agentGet, estimateRun, workflowCreate, workflowSave, workflowStart } from "../api.ts";
  import { AttachedFiles } from "../stores/attachments.svelte.ts";
  import AtMenu from "./attachments/AtMenu.svelte";
  import AttachedList from "./attachments/AttachedList.svelte";
  import { workflows } from "../stores/workflows.svelte.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import { slugify } from "../workflow.ts";
  import { agents } from "../stores/agents.svelte.ts";

  import { errorText } from "../api.ts";
  import { integrations } from "../stores/integrations.svelte.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { ago, duration, runTitle, shorten } from "../format.ts";
  import { DEFAULT_BUDGET, canLimit, destination, grantSummary, onByDefault, providerName } from "../newRun.ts";
  import { type PickKind, modelPicks } from "../choices.ts";
  import { toolGroups } from "../toolGroups.ts";
  import { Avatar, Badge, BrandLogo, Button, Callout, Card, Checkbox, Chip, ChipChoice, ChoiceCards, Field, Icon, Input, Kbd, KeyValue, Modal, NumberStepper, Page, PageHeader, Segmented, Select, Switch, Textarea } from "../ui/index.ts";
  import StatusBadge from "./StatusBadge.svelte";

  const examples = [
    tr("newRun.whatIs1723"),
    tr("newRun.whatTimeIsIt"),
    tr("newRun.recallResult"),
    tr("newRun.countTheWordsIn"),
  ];

  let prompt = $state(store.draft);
  // Carried over from Home once.
  store.draft = "";
  let workspace = $state("");
  // Files the run is given to read: chosen with the button, with `@` in the prompt, or dropped on the window (ADR-0049).
  const attached = new AttachedFiles(() => workspace.trim() || undefined);
  if (store.draftFiles.length) void attached.add(store.draftFiles);
  store.draftFiles = [];
  let promptField = $state<HTMLTextAreaElement | undefined>();
  let stopDrops: (() => void) | null = null;
  onMount(async () => {
    promptField = document.getElementById("prompt") as HTMLTextAreaElement | undefined;
    stopDrops = await attached.listen();
  });
  onDestroy(() => stopDrops?.());
  $effect(() => {
    void workspace;
    // Asked without following the files it reads: this runs when the workspace changes, not whenever a file is added.
    untrack(() => void attached.recheck());
  });
  let allowRead = $state("*");
  let allowWrite = $state("");
  // "" means: whatever the default is (shown in the first card).
  let model = $state("");
  // Run as an agent: it brings its own instructions, tools and access, and this form can only narrow them.
  // One choice: nothing, an agent, or a team (`team:slug`), which runs its lead with the members to ask.
  let choice = $state("");
  const team = $derived(choice.startsWith("team:") ? agents.team(choice.slice(5)) : undefined);
  const agentSlug = $derived(team ? team.team.lead : choice.startsWith("team:") || choice.startsWith("workflow:") ? "" : choice);
  // Workflows with a manual start can be run from here: what you write is what the workflow receives as `trigger.payload.prompt`.
  const workflowChoices = $derived((workflows.overview?.cards ?? []).filter((c) => c.workflow.live_version && c.triggers.some((t) => t.kind === "manual")));
  const picked = $derived(choice.startsWith("workflow:") ? workflowChoices.find((c) => c.workflow.id === choice.slice(9)) : undefined);
  $effect(() => {
    void workflows.refresh();
  });
  let savingAs = $state(false);
  let workflowName = $state("");
  let savingBusy = $state(false);
  let agentDetail = $state<AgentDetail | null>(null);
  $effect(() => {
    const slug = agentSlug;
    agentDetail = null;
    if (slug) void agentGet(slug).then((d) => { if (agentSlug === slug) agentDetail = d; }).catch(() => {});
  });
  $effect(() => {
    if (!agents.loaded) void agents.refresh();
  });
  // What the person changed from the defaults. Offer the tools that need nothing more than a tool permission; file tools
  // need a workspace, so they start off.
  let overrides = $state<Record<string, boolean>>({});
  let pickError = $state<string | null>(null);
  // What the run may use from memory. All on by default; each can be switched off for one run.
  let useConversation = $state(true);
  let useMemory = $state(true);
  let useKnowledge = $state(true);
  // Continuing a conversation from the Run view (the Continue button) or starting a new one.
  const continuing = $derived(store.continuing);

  // The limits of the run. Empty sets none here (an agent keeps its own). A limit chosen here only narrows an agent's.
  let chosenBudget = $state<string | null>(null);
  const defaultRef = $derived(store.models && "Ok" in store.models.default ? store.models.default.Ok : null);
  const budget = $derived(chosenBudget ?? (canLimit(model || (agents.cards.find((c) => c.slug === agentSlug)?.default_model ?? ""), defaultRef, store.models?.models ?? []) ? DEFAULT_BUDGET : ""));
  let minutes = $state("");
  let steps = $state("");
  const num = (text: string) => parseNumber(text);
  const budgetOk = $derived(num(budget) === null || (Number.isFinite(num(budget)!) && num(budget)! > 0));
  const minutesOk = $derived(num(minutes) === null || (Number.isInteger(num(minutes)!) && num(minutes)! >= 1 && num(minutes)! <= 1440));
  const stepsOk = $derived(num(steps) === null || (Number.isInteger(num(steps)!) && num(steps)! >= 1 && num(steps)! <= 1000));
  const limitsOk = $derived(budgetOk && minutesOk && stepsOk);
  const limits = $derived({
    ...(num(budget) !== null && budgetOk ? { max_cost_micros: Math.round(num(budget)! * 1_000_000) } : {}),
    ...(num(minutes) !== null && minutesOk ? { max_seconds: num(minutes)! * 60 } : {}),
    ...(num(steps) !== null && stepsOk ? { max_iterations: num(steps)! } : {}),
  });

  // What the run would probably cost and how long it would take, from what similar runs took. Asked a moment after typing stops.
  let estimate = $state<RunEstimate | null>(null);
  $effect(() => {
    const [chars, wanted, slug, files] = [prompt.length, model, agentSlug, attached.chars];
    estimate = null;
    if (mode === "workflow") return;
    const timer = setTimeout(() => {
      void estimateRun(chars, files, wanted, slug).then((e) => (estimate = e)).catch(() => (estimate = null));
    }, 300);
    return () => clearTimeout(timer);
  });
  const expected = $derived(
    estimate === null
      ? null
      : `${estimate.cost_micros === null ? tr("newRun.costUnknown") : `≈ ${fmt.usd2(estimate.cost_micros)}`} · ${duration(estimate.active_ms)}`,
  );
  const expectedBasis = $derived(
    estimate === null
      ? ""
      : estimate.basis.kind === "history"
        ? tr("newRun.fromYourLastSimilarRuns", { count: estimate.basis.runs })
        : tr("newRun.aRoughGuessFewerThan"),
  );

  // What the run may reach beyond the built-in tools: MCP servers, databases, code, and hosts, repositories and channels by name.
  let pickedServers = $state<Record<string, boolean>>({});
  let pickedDbs = $state<Record<string, boolean>>({});
  let dbWrites = $state<Record<string, boolean>>({});
  let pickedCode = $state<Record<string, boolean>>({});
  let hosts = $state("");
  let repos = $state("");
  let jira = $state("");
  let chat = $state("");
  let gitBranches = $state("");
  let gitPush = $state("");
  const builtinTools = $derived(store.tools.filter((t) => !t.source || t.source.kind === "builtin" || t.source.kind === "memory"));
  const readyServers = $derived(integrations.servers.filter((s) => s.enabled && s.tools_ready > 0));
  const databases = $derived(integrations.connections.filter((c) => c.kind === "sqlite" || c.kind === "postgres"));
  const reach = $derived(
    readyServers.length + databases.length > 0 || integrations.connections.length > 0 || integrations.servers.length > 0,
  );
  const names = (text: string) => text.split(/[\n,]/).map((s) => s.trim()).filter(Boolean);
  const chosen_ = (picked: Record<string, boolean>) => Object.entries(picked).filter(([, on]) => on).map(([k]) => k);

  // File and git tools need a folder and grants of their own, so they start off.
  const isOn = (id: string) => overrides[id] ?? onByDefault(id);

  const groups = $derived(toolGroups(builtinTools));
  let opened = $state<Record<string, boolean>>({});
  const setGroup = (tools: { id: string }[], on: boolean) => tools.forEach((t) => (overrides[t.id] = on));
  // "Recommended" is what the form starts with: everything that needs no folder of its own.
  const preset = $derived.by(() => {
    if (builtinTools.every((t) => overrides[t.id] === undefined || overrides[t.id] === onByDefault(t.id))) return "recommended";
    return builtinTools.every((t) => isOn(t.id) === t.annotations.read_only) ? "read" : "custom";
  });
  function choosePreset(next: string) {
    if (next === "recommended") overrides = {};
    else if (next === "read") overrides = Object.fromEntries(builtinTools.map((t) => [t.id, t.annotations.read_only]));
  }

  // The model: the default, the few worth naming, or any other from the list.
  const PICK: Record<PickKind, { label: Key; icon: string }> = {
    free: { label: "pickers.model.free", icon: "sparkles" },
    cheap: { label: "pickers.model.cheap", icon: "activity" },
    capable: { label: "pickers.model.capable", icon: "bot" },
    local: { label: "pickers.model.local", icon: "monitor" },
  };
  const picks = $derived(modelPicks(store.models?.models ?? []));
  const listedModel = $derived(model === "" || model === "demo" || picks.some((p) => p.model.reference === model));

  // Limits: pills for the usual amounts, a stepper for the rest. Zero on a stepper means no limit of its own.
  const BUDGETS = [0.1, 0.5, 1, 5];
  const budgetChoices = $derived(
    [...new Set([...BUDGETS, ...(num(budget) ? [num(budget)!] : [])])]
      .sort((a, b) => a - b)
      .map((n) => ({ value: String(n), label: fmt.usd2(n * 1_000_000) })),
  );
  // Access to the folder, in words; patterns are for who wants them.
  let readChoice = $state<"all" | "some">("all");
  let writeChoice = $state<"none" | "all" | "some">("none");
  function chooseRead(next: string) {
    readChoice = next as typeof readChoice;
    allowRead = next === "all" ? "*" : "";
  }
  function chooseWrite(next: string) {
    writeChoice = next as typeof writeChoice;
    allowWrite = next === "all" ? "*" : "";
  }
  let moreReach = $state(false);
  const stepTools = $derived(agents.cards.length || workflowChoices.length ? 3 : 2);
  const stepModel = $derived(agentSlug ? stepTools : stepTools + 1);

  const how = (t: { requires_approval: boolean; annotations: { read_only: boolean } }) =>
    t.requires_approval ? tr("newRun.asksFirst") : t.annotations.read_only ? "read-only" : tr("newRun.changesThings");
  const howTone = (t: { requires_approval: boolean; annotations: { read_only: boolean } }) =>
    t.requires_approval ? "warn" : t.annotations.read_only ? "ok" : "err";

  const defaultName = $derived(store.models && "Ok" in store.models.default ? store.models.default.Ok : tr("newRun.theBuiltInDemo"));
  const chosen = $derived(store.models?.models.find((m) => m.reference === model));
  const goesToCloud = $derived(!!model && model !== "demo" && !chosen?.local);

  async function pickWorkspace() {
    pickError = null;
    try {
      const folder = await open({ directory: true, multiple: false, title: tr("newRun.chooseTheWorkspaceFolder") });
      if (typeof folder === "string") workspace = folder;
    } catch (e) {
      pickError = errorText(e);
    }
  }

  // Run as: a plain run, an agent, or a team. `choice` keeps the three apart (empty, a slug, `team:slug`).
  const mode = $derived(choice.startsWith("team:") ? "team" : choice.startsWith("workflow:") ? "workflow" : choice ? "agent" : "plain");
  function setMode(next: string) {
    if (next === "plain") choice = "";
    else if (next === "agent") choice = agents.cards[0]?.slug ?? "";
    else if (next === "workflow") choice = workflowChoices[0] ? `workflow:${workflowChoices[0].workflow.id}` : "";
    else choice = agents.teams[0] ? `team:${agents.teams[0].team.slug}` : "";
  }
  const where = $derived(
    destination(model, store.models && "Ok" in store.models.default ? store.models.default.Ok : null, store.models?.models ?? []),
  );
  // What this run may use, for the "Before you start" summary.
  const grantedTools = $derived(
    agentSlug && agentDetail
      ? agentDetail.version.spec.tools.map((id) => store.tools.find((t) => t.id === id)).filter((t): t is NonNullable<typeof t> => !!t)
      : builtinTools.filter((t) => isOn(t.id)),
  );
  const grants = $derived(grantSummary(grantedTools));
  const asking = $derived(grantedTools.filter((t) => t.requires_approval));
  const recent = $derived(
    store.runs.filter((r) => (team ? r.agent?.team === team.team.slug : agentSlug ? r.agent?.slug === agentSlug : false)).slice(0, 3),
  );
  const memoryOn = $derived.by(() => {
    const on = [useConversation ? tr("newRun.memoryOn.conversation") : null, useMemory ? tr("newRun.memoryOn.memory") : null, useKnowledge ? tr("newRun.memoryOn.documents") : null].filter((v) => v !== null);
    return on.length ? fmt.list(on) : tr("newRun.memoryOn.none");
  });
  const shortcut = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent) ? "⌘↵" : tr("newRun.ctrl");
  function onkey(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter" && prompt.trim() && !store.busy) submit(event);
  }

  const lines = (text: string) => text.split(/[\n,]/).map((s) => s.trim()).filter(Boolean);

  async function saveAsWorkflow() {
    const slug = slugify(workflowName);
    if (!slug) return;
    savingBusy = true;
    try {
      const made = await workflowCreate(slug, workflowName.trim());
      const spec = structuredClone($state.snapshot(made.draft));
      const kind = team
        ? { type: "team" as const, team: team.team.slug, prompt: prompt.trim() }
        : { type: "agent" as const, agent: agentSlug, prompt: prompt.trim(), ...(model ? { model } : {}) };
      spec.steps.push({ id: team ? "team" : "agent", title: team ? tr("newRun.ask", { name: team.team.name }) : tr("newRun.ask2", { agentSlug: agentDetail?.version.spec.name ?? agentSlug }), x: 96, y: 176, kind });
      spec.edges.push({ from: spec.steps[0].id, to: spec.steps[1].id });
      await workflowSave(made.id, spec);
      savingAs = false;
      workflowName = "";
      toast.ok(tr("newRun.savedAsAWorkflow"));
      store.showWorkflows("editor", made.id);
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      savingBusy = false;
    }
  }

  function submit(event: Event) {
    event.preventDefault();
    if (picked) {
      void (async () => {
        try {
          const manual = picked.triggers.find((t) => t.kind === "manual");
          const run = await workflowStart(picked.workflow.id, false, { prompt: prompt.trim() }, manual?.step);
          store.showWorkflows("run", picked.workflow.id, run.id);
        } catch (e) {
          toast.err(errorText(e));
        }
      })();
      return;
    }
    if (agentSlug) {
      void store.startAgent({
        slug: agentSlug,
        team: team?.team.slug,
        prompt: prompt.trim(),
        model: model || undefined,
        conversation: continuing?.id,
        memory: { conversation: useConversation, long_term: useMemory, knowledge: useKnowledge, operations: useMemory },
        attachments: attached.paths,
        ...limits,
      });
      return;
    }
    void store.start({
      prompt: prompt.trim(),
      allow_tools: builtinTools.map((t) => t.id).filter(isOn),
      integrations: {
        mcp: chosen_(pickedServers),
        db: chosen_(pickedDbs).map((n) => (dbWrites[n] ? `${n}:write` : n)),
        code: chosen_(pickedCode),
        http: names(hosts),
        repo: names(repos),
        jira: names(jira),
        chat: names(chat),
        // Git works on the repository of the workspace, so without a folder there is nothing to grant.
        git: workspace ? names(gitBranches) : [],
        git_push: workspace ? names(gitPush) : [],
      },
      allow_read: workspace ? lines(allowRead) : [],
      allow_write: workspace ? lines(allowWrite) : [],
      workspace: workspace || undefined,
      model: model || undefined,
      conversation: continuing?.id,
      memory: { conversation: useConversation, long_term: useMemory, knowledge: useKnowledge, operations: useMemory },
      attachments: attached.paths,
      ...limits,
    });
  }
</script>

<svelte:window onkeydown={onkey} />

<form class="h-full min-h-0" onsubmit={submit}>
  <Page>
    <PageHeader title={tr("common.newRun")} subtitle={tr("newRun.sayWhatYouWant")} glow />

    <div class="grid items-start gap-5 @page-wide:grid-cols-[minmax(0,1fr)_minmax(320px,26rem)]">
      <div class="min-w-0 space-y-5">
        <Card title={tr("newRun.whatShouldItDo")} step={1}>
          <div class="relative">
            <Textarea id="prompt" rows={5} bind:value={prompt} maxlength={20000} placeholder={tr("newRun.forExampleWhatIs")} aria-label={tr("newRun.whatShouldItDo")} />
            {#if mode !== "workflow"}<AtMenu field={promptField} bind:value={prompt} workspace={workspace.trim() || undefined} onchoose={(path) => void attached.add([path])} />{/if}
            {#if attached.dropping && mode !== "workflow"}
              <div class="pointer-events-none absolute inset-0 grid place-items-center rounded-lg border-2 border-dashed border-accent-ink bg-accent-soft text-base font-medium text-accent-ink" role="status">
                <span class="inline-flex items-center gap-2"><Icon name="paperclip" size={16} />{tr("attach.dropFilesToAttach")}</span>
              </div>
            {/if}
          </div>
          {#if mode !== "workflow"}<p class="mt-1.5 text-xs text-muted">{tr("newRun.plainWordsAttachDocuments")}</p>{/if}
          <div class="mt-3 flex flex-wrap gap-2">
            {#each examples as example}<Chip onclick={() => (prompt = example)}>{example}</Chip>{/each}
          </div>
          {#if mode !== "workflow"}
            <div class="mt-4">
              <AttachedList files={attached.files} onremove={(path) => attached.remove(path)} onattach={() => void attached.choose()} />
            </div>
          {/if}
        </Card>

        {#if agents.cards.length || workflowChoices.length}
          <Card title={tr("newRun.whoDoesIt")} step={2}>
          <section aria-label={tr("newRun.runAs")} class="space-y-3">
            <div class="flex flex-wrap items-center gap-3">
              <Segmented
                label={tr("newRun.runAs")}
                bind:value={() => mode, setMode}
                options={[
                  { value: "plain", label: tr("newRun.mode.plain"), icon: "terminal" },
                  ...(agents.cards.length ? [{ value: "agent", label: tr("common.agent"), icon: "bot" }] : []),
                  ...(agents.teams.length ? [{ value: "team", label: tr("newRun.mode.team"), icon: "users" }] : []),
                  ...(workflowChoices.length ? [{ value: "workflow", label: tr("newRun.mode.workflow"), icon: "workflow" }] : []),
                ]}
              />
            </div>
            {#if mode === "team"}
              <ul class="card-grid" aria-label={tr("common.teams")}>
                {#each agents.teams as t (t.team.slug)}
                  {@const on = choice === `team:${t.team.slug}`}
                  <li>
                    <button type="button" aria-pressed={on} onclick={() => (choice = `team:${t.team.slug}`)} class="flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition duration-150 {on ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel hover:border-line-strong'}">
                      <Avatar emoji={t.team.avatar.emoji} color={t.team.avatar.color} image={t.team.avatar.image} size="md" />
                      <span class="min-w-0 flex-1"><span class="block truncate text-md font-semibold">{t.team.name}</span><span class="block truncate text-xs text-muted">{tr("newRun.leadAgents", { count: t.team.members.length + 1 })}</span></span>
                      {#if on}<Icon name="check" size={15} class="text-accent-ink" />{/if}
                    </button>
                  </li>
                {/each}
              </ul>
            {:else if mode === "workflow"}
              <ul class="card-grid" aria-label={tr("common.workflows")}>
                {#each workflowChoices as c (c.workflow.id)}
                  {@const on = choice === `workflow:${c.workflow.id}`}
                  <li>
                    <button type="button" aria-pressed={on} onclick={() => (choice = `workflow:${c.workflow.id}`)} class="flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition duration-150 {on ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel hover:border-line-strong'}">
                      <span class="grid size-8 shrink-0 place-items-center rounded-lg bg-node-trigger/14 text-node-trigger"><Icon name="workflow" size={16} /></span>
                      <span class="min-w-0 flex-1"><span class="block truncate text-md font-semibold">{c.workflow.draft.name}</span><span class="block truncate text-xs text-muted">{tr("newRun.workflowSteps", { version: c.workflow.live_version ?? 0, count: c.workflow.draft.steps.length })}</span></span>
                      {#if on}<Icon name="check" size={15} class="text-accent-ink" />{/if}
                    </button>
                  </li>
                {/each}
              </ul>
              <p class="text-sm text-muted"><Rich id="newRun.whatYouWriteBelow">{#snippet payload()}<code class="mono">trigger.payload.prompt</code>{/snippet}</Rich></p>
            {:else if mode === "agent"}
              <ul class="card-grid" aria-label={tr("common.agents")}>
                {#each agents.cards as c (c.slug)}
                  {@const on = choice === c.slug}
                  <li>
                    <button type="button" aria-pressed={on} onclick={() => (choice = c.slug)} class="flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition duration-150 {on ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel hover:border-line-strong'}">
                      <Avatar emoji={c.emoji} color={c.color} image={c.image} size="md" />
                      <span class="min-w-0 flex-1"><span class="block truncate text-md font-semibold">{c.name}</span><span class="mono block truncate text-xs text-muted">v{c.version} · {c.default_model}</span></span>
                      {#if on}<Icon name="check" size={15} class="text-accent-ink" />{/if}
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
            {#if team}
              <p class="text-sm text-muted">{tr("newRun.leadsAndMayHand", { lead: team.lead?.name ?? team.team.lead, count: team.team.members.length })}</p>
            {:else if agentDetail}
              <p class="text-sm text-muted">{tr("newRun.itKeepsItsInstructions")}</p>
            {/if}
          </section>
          </Card>
        {/if}

        {#if !agentSlug}
          <Card title={tr("newRun.whatItMayUse")} step={stepTools} padding="none">
            <div class="flex flex-wrap items-center gap-3 border-b border-line-soft px-4 py-3">
              <p class="min-w-0 flex-1 basis-56 text-sm text-muted"><Rich id="newRun.anythingMarked">{#snippet mark()}<span class="font-semibold text-fg">{tr("newRun.asksMark")}</span>{/snippet}</Rich></p>
              <ChipChoice
                label={tr("newRun.presets")}
                value={preset}
                onchange={choosePreset}
                options={[
                  { value: "read", label: tr("allowance.preset.read") },
                  { value: "recommended", label: tr("allowance.preset.recommended") },
                  { value: "custom", label: tr("newRun.custom") },
                ]}
              />
            </div>
            <ul class="divide-y divide-line-soft">
              {#each groups as g (g.group.id)}
                {@const on = g.tools.filter((t) => isOn(t.id)).length}
                <li>
                  <div class="flex items-center gap-3 px-4 py-3">
                    <span class="grid size-9 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-ink"><Icon name={g.group.icon} size={16} /></span>
                    <button type="button" class="min-w-0 flex-1 text-left" aria-expanded={!!opened[g.group.id]} onclick={() => (opened[g.group.id] = !opened[g.group.id])}>
                      <span class="block text-base font-semibold">{tr(g.group.label)}</span>
                      <span class="tnum block text-sm text-muted">{tr("newRun.toolsOn", { on, count: g.tools.length })}</span>
                    </button>
                    <Switch checked={on > 0} aria-label={tr(g.group.label)} onchange={(e) => setGroup(g.tools, e.currentTarget.checked)} />
                  </div>
                  {#if opened[g.group.id]}
                    <ul class="bg-panel-2 px-4 py-2">
                      {#each g.tools as tool (tool.id)}
                        <li class="flex items-center gap-3 py-1.5">
                          <Switch checked={isOn(tool.id)} aria-label={tool.id} onchange={(e) => (overrides[tool.id] = e.currentTarget.checked)} />
                          <span class="mono min-w-0 flex-1 truncate text-sm">{tool.id}</span>
                          <Badge tone={howTone(tool)}>{how(tool)}</Badge>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                </li>
              {/each}
            </ul>
          </Card>

          <Card title={tr("newRun.serversAndServices")} icon="plug">
            {#if !reach}
              <p class="text-sm text-muted">
                <Rich id="newRun.nothingIsConnectedYet">
                  {#snippet connect()}<button type="button" class="text-accent-ink underline" onclick={() => store.showIntegrations("catalogue")}>{tr("newRun.connectAServerOr")}</button>{/snippet}
                </Rich>
              </p>
            {:else}
              <p class="mb-3 text-sm text-muted">{tr("newRun.aRunReachesOnly")}</p>
              {#if readyServers.length}
                <p class="mb-1.5 text-xs font-medium text-muted">{tr("newRun.mcpServers")}</p>
                <div class="mb-4 flex flex-wrap gap-2">
                  {#each readyServers as server (server.name)}
                    <button
                      type="button"
                      aria-pressed={!!pickedServers[server.name]}
                      onclick={() => (pickedServers[server.name] = !pickedServers[server.name])}
                      class="flex items-center gap-2 rounded-xl border px-2.5 py-1.5 text-left transition duration-150 {pickedServers[server.name] ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel hover:border-line-strong'}"
                    >
                      <BrandLogo name={server.logo ?? (server.kind === "http" ? "globe" : "server")} size={28} />
                      <span><span class="block text-base font-medium">{server.name}</span><span class="tnum block text-xs text-muted">{tr("newRun.toolsReady", { tools_ready: server.tools_ready })}</span></span>
                      {#if pickedServers[server.name]}<Icon name="check" size={14} class="text-accent-ink" />{/if}
                    </button>
                  {/each}
                </div>
              {/if}
              {#if databases.length}
                <p class="mb-1.5 text-xs font-medium text-muted">{tr("newRun.databases")}</p>
                <div class="mb-4 space-y-2">
                  {#each databases as db (db.id)}
                    <div class="flex flex-wrap items-center gap-3 rounded-xl border px-3 py-2 {pickedDbs[db.name] ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel'}">
                      <Checkbox checked={!!pickedDbs[db.name]} onchange={(e) => (pickedDbs[db.name] = e.currentTarget.checked)}>
                        <BrandLogo name={db.kind} size={24} class="mr-1 inline-grid align-middle" /> <span class="mono text-sm font-medium">{db.name}</span>
                      </Checkbox>
                      {#if pickedDbs[db.name]}<Switch bind:checked={dbWrites[db.name]} class="ml-auto">{tr("newRun.allowWritesEachAsks")}</Switch>{/if}
                    </div>
                  {/each}
                </div>
              {/if}
              <p class="mb-1.5 text-xs font-medium text-muted">{tr("common.code")}</p>
              <div class="mb-4 flex flex-wrap gap-2">
                <Chip selected={!!pickedCode.javascript} onclick={() => (pickedCode.javascript = !pickedCode.javascript)}>{tr("newRun.runJavascript")}</Chip>
                <Chip selected={!!pickedCode.python} onclick={() => (integrations.sandbox?.python ? (pickedCode.python = !pickedCode.python) : store.showIntegrations("connections"))}>
                  {integrations.sandbox?.python ? tr("newRun.runPython") : tr("newRun.runPythonInstallFirst")}
                </Chip>
              </div>
              <Button size="sm" variant="ghost" icon={moreReach ? "chevron-down" : "plus"} aria-expanded={moreReach} onclick={() => (moreReach = !moreReach)}>{tr("newRun.moreReach")}</Button>
              {#if moreReach}
                <div class="mt-3">
              <div class="grid gap-3 sm:grid-cols-2">
                <Field label={tr("newRun.webHosts")} hint={tr("newRun.commaSeparatedForExample")}>
                  {#snippet children(f)}<Input id={f.id} mono bind:value={hosts} placeholder="none" />{/snippet}
                </Field>
                <Field label={tr("newRun.repositories")} hint={tr("newRun.ownerRepoOrOwner")}>
                  {#snippet children(f)}<Input id={f.id} mono bind:value={repos} placeholder="none" />{/snippet}
                </Field>
                <Field label={tr("newRun.jiraProjects")} hint={tr("newRun.keyOrKeyWrite")}>
                  {#snippet children(f)}<Input id={f.id} mono bind:value={jira} placeholder="none" />{/snippet}
                </Field>
                <Field label={tr("newRun.chatChannels")} hint={tr("newRun.slackAlertsDiscordChannel")}>
                  {#snippet children(f)}<Input id={f.id} mono bind:value={chat} placeholder="none" />{/snippet}
                </Field>
              </div>
                </div>
              {/if}
            {/if}
          </Card>

          <Card title={tr("newRun.workspaceFolder")} icon="folder">
            <p class="mb-3 text-sm text-muted">{tr("newRun.theFileToolsAre")}</p>
            <div class="flex flex-wrap items-center gap-3 rounded-xl border border-dashed border-line-strong px-3 py-2.5">
              <Icon name="folder" size={16} class="text-accent-ink" />
              <span class="mono min-w-0 flex-1 basis-48 text-sm break-all">{workspace || tr("common.noFolderChosen")}</span>
              {#if workspace}<Button size="sm" variant="ghost" icon="x" onclick={() => (workspace = "")}>{tr("common.remove")}</Button>{/if}
              <Button size="sm" icon="folder" onclick={pickWorkspace}>{tr("common.choose")}</Button>
            </div>
            {#if pickError}<p class="mt-2 text-sm text-err" role="alert">{pickError}</p>{/if}
            {#if workspace}
              <div class="mt-4 space-y-3">
                <div>
                  <p class="mb-1.5 text-sm font-medium">{tr("newRun.mayReadPatterns")}</p>
                  <ChipChoice label={tr("newRun.mayReadPatterns")} value={readChoice} onchange={chooseRead} options={[{ value: "all", label: tr("newRun.allOfTheFolder") }, { value: "some", label: tr("newRun.somePatterns") }]} />
                  {#if readChoice === "some"}<Input class="mt-2 max-w-md" mono bind:value={allowRead} aria-label={tr("newRun.mayReadPatterns")} placeholder={tr("newRun.orDocs")} />{/if}
                </div>
                <div>
                  <p class="mb-1.5 text-sm font-medium">{tr("newRun.mayWritePatterns")}</p>
                  <ChipChoice label={tr("newRun.mayWritePatterns")} value={writeChoice} onchange={chooseWrite} options={[{ value: "none", label: tr("newRun.nothing") }, { value: "all", label: tr("newRun.allOfTheFolder") }, { value: "some", label: tr("newRun.somePatterns") }]} />
                  {#if writeChoice === "some"}<Input class="mt-2 max-w-md" mono bind:value={allowWrite} aria-label={tr("newRun.mayWritePatterns")} placeholder={tr("newRun.noneOrOut")} />{/if}
                </div>
              </div>
              <div class="mt-4 grid gap-3 sm:grid-cols-2">
                <Field label={tr("newRun.gitBranches")} hint={tr("newRun.gitBranchesHint")}>
                  {#snippet children(f)}<Input id={f.id} mono bind:value={gitBranches} placeholder="none" />{/snippet}
                </Field>
                <Field label={tr("newRun.gitPush")} hint={tr("newRun.gitPushHint")}>
                  {#snippet children(f)}<Input id={f.id} mono bind:value={gitPush} placeholder="none" />{/snippet}
                </Field>
              </div>
            {/if}
          </Card>
        {/if}

        <Card title={tr("newRun.modelAndLimits")} step={stepModel}>
          <p class="mb-2 text-base font-medium">{tr("newRun.whichModelAnswers")}</p>
          <ChoiceCards
            label={tr("newRun.whichModelAnswers")}
            bind:value={model}
            options={[
              { value: "", label: agentDetail ? tr("newRun.agentDefault") : tr("newRun.default"), description: agentDetail ? agentDetail.version.spec.models.default : defaultName, icon: "sparkles" },
              ...picks.map((p) => ({ value: p.model.reference, label: tr(PICK[p.kind].label), description: p.model.name, icon: PICK[p.kind].icon })),
              { value: "demo", label: tr("newRun.demoBuiltInNo"), icon: "terminal" },
            ]}
          />
          <div class="mt-2.5 max-w-sm">
            <Select aria-label={tr("pickers.model.other")} value={listedModel ? "-" : model} onchange={(e) => (model = e.currentTarget.value)}>
              <option value="-" disabled>{tr("pickers.model.other")}</option>
              {#each store.models?.routes ?? [] as r (r)}<option value={"route:" + r}>{tr("newRun.routeOption", { name: r })}</option>{/each}
              {#each store.models?.aliases ?? [] as a (a)}<option value={a}>{tr("newRun.aliasOption", { name: a })}</option>{/each}
              {#each store.models?.models ?? [] as m (m.reference)}
                <option value={m.reference}>{[m.reference, m.local ? tr("newRun.onThisComputer") : null].filter(Boolean).join(" · ")}</option>
              {/each}
            </Select>
          </div>
          {#if mode !== "workflow"}
            <div class="mt-4 border-t border-line-soft pt-4">
              <h4 class="text-base font-semibold">{tr("newRun.limits")}</h4>
              <p class="mb-3 text-sm text-muted">{agentSlug ? tr("newRun.limitsOnlyNarrow") : tr("newRun.limitsStopTheRun")}</p>
              <p class="mb-1.5 text-sm font-medium">{tr("newRun.budget")}</p>
              <ChipChoice label={tr("newRun.budget")} value={num(budget) === null ? "none" : String(num(budget))} onchange={(v) => (chosenBudget = v === "none" ? "" : v)} options={[{ value: "none", label: tr("pickers.noLimit") }, ...budgetChoices]} />
              <div class="mt-4 flex flex-wrap gap-6">
                <div>
                  <p class="mb-1.5 text-sm font-medium">{tr("newRun.time")}</p>
                  <NumberStepper label={tr("newRun.minutesOfWork")} min={0} max={1440} step={1} format={(n) => (n === 0 ? tr("newRun.standard") : tr("newRun.minutesShort", { count: n }))} bind:value={() => num(minutes) ?? 0, (n) => (minutes = n === 0 ? "" : String(n))} />
                </div>
                <div>
                  <p class="mb-1.5 text-sm font-medium">{tr("newRun.steps")}</p>
                  <NumberStepper label={tr("newRun.modelStepsAtMost")} min={0} max={1000} step={1} format={(n) => (n === 0 ? tr("newRun.standard") : fmt.number(n))} bind:value={() => num(steps) ?? 0, (n) => (steps = n === 0 ? "" : String(n))} />
                </div>
              </div>
            </div>
          {/if}
          <div class="mt-3">
            {#if where.kind === "cloud"}
              <Callout tone="info" icon="cloud">{tr("newRun.receivesTheConversationOf", { provider: providerName(where.provider) })}</Callout>
            {:else if where.kind === "routed"}
              <Callout tone="info" icon="route"><Rich id="newRun.theRoute">{#snippet name()}<span class="mono">{where.kind === "routed" ? where.name : ""}</span>{/snippet}</Rich></Callout>
            {:else if where.kind === "local"}
              <Badge tone="ok" dot>{tr("newRun.staysOnThisComputer")}</Badge>
            {:else}
              <p class="flex items-center gap-1.5 text-sm text-muted"><Icon name="info" size={14} /> {tr("newRun.noProviderIsSet")}</p>
            {/if}
          </div>

          <div class="mt-5 border-t border-line-soft pt-4">
            {#if continuing}
              <Callout tone="info" icon="history">
                {tr("newRun.continuingAConversationThat", { prompt: continuing.prompt.length > 70 ? continuing.prompt.slice(0, 70) + "…" : continuing.prompt })}
                <button type="button" class="ml-1 underline" onclick={() => (store.continuing = null)}>{tr("newRun.startANewOne")}</button>
              </Callout>
            {:else}
              <p class="text-sm text-muted">{tr("newRun.thisStartsANew")}</p>
            {/if}
            <div class="mt-3 space-y-2.5">
              <Switch bind:checked={useConversation}>{tr("newRun.earlierRunsOfThis")}</Switch>
              <Switch bind:checked={useMemory}>{tr("newRun.thingsYouAskedIt")}</Switch>
              <Switch bind:checked={useKnowledge}>{tr("newRun.indexedDocuments")}</Switch>
            </div>
            <p class="mt-3 text-xs text-muted">{tr("newRun.whatIsUsedIs")}</p>
          </div>
        </Card>

        {#if store.error}<Callout tone="err">{store.error}</Callout>{/if}

      </div>

      <aside class="space-y-5 lg:sticky lg:top-0" aria-label={tr("newRun.beforeYouStart")}>
        <Card title={tr("newRun.beforeYouStart")} icon="shield">
          <KeyValue
            items={[
              { key: team ? tr("newRun.key.lead") : agentSlug ? tr("common.agent") : tr("newRun.runAs"), value: team ? (team.lead?.name ?? team.team.lead) : agentDetail ? `${agentDetail.version.spec.name} v${agentDetail.agent.current_version}` : tr("newRun.mode.plain") },
              { key: tr("newRun.key.mayAsk"), value: team ? fmt.list(team.members.map((m) => m.name)) : null },
              { key: tr("newRun.key.tools"), value: grants.asks ? tr("newRun.grantedWithAsks", { granted: grants.granted, asks: grants.asks }) : tr("newRun.granted", { granted: grants.granted }) },
              { key: tr("newRun.key.model"), value: where.kind === "demo" ? "demo" : model || (agentDetail ? agentDetail.version.spec.models.default : defaultName), mono: true },
              { key: tr("newRun.key.memory"), value: memoryOn },
              { key: tr("newRun.attached"), value: attached.files.length ? tr("newRun.countFilesSize", { count: attached.files.length, size: fmt.bytes(attached.bytes) }) : null },
              { key: tr("newRun.expected"), value: expected },
              { key: tr("newRun.budget"), value: limits.max_cost_micros ? fmt.usd2(limits.max_cost_micros) : null },
            ]}
          />
          {#if expectedBasis}<p class="mt-2 text-xs text-faint">{expectedBasis} {tr("newRun.itIsAGuess")}</p>{/if}
          <p class="mt-3 text-xs text-muted">{tr("newRun.anythingThatChangesSomething")}</p>
        </Card>
        {#if asking.length}
          <Card title={tr("newRun.willAsk")} icon="shield">
            <ul class="space-y-1.5">
              {#each asking as t (t.id)}<li class="flex items-center gap-2 text-sm"><Icon name="check" size={13} class="text-warn" /><span class="mono">{t.id}</span></li>{/each}
            </ul>
          </Card>
        {/if}
        <div class="flex flex-col gap-2">
          <Button variant="primary" size="lg" icon="play" type="submit" class="w-full justify-center" loading={store.busy} disabled={!prompt.trim() || !limitsOk || (mode === "workflow" && !picked)}>{mode === "workflow" ? tr("newRun.runWorkflow") : tr("newRun.startRun")}</Button>
          {#if agentSlug && prompt.trim()}<Button type="button" variant="ghost" icon="workflow" class="w-full justify-center" onclick={() => { workflowName = shorten(prompt.trim(), 40); savingAs = true; }}>{tr("newRun.saveAsWorkflow")}</Button>{/if}
          <p class="flex items-center justify-center gap-1.5 text-xs text-muted"><Kbd>{shortcut}</Kbd> {tr("newRun.toStart")}</p>
        </div>
        {#if recent.length}
          <Card title={team ? tr("newRun.recentWithThisTeam") : tr("newRun.recentWithThisAgent")} icon="history" padding="none">
            <ul class="divide-y divide-line-soft">
              {#each recent as run (run.id)}
                <li>
                  <button type="button" class="flex w-full items-center gap-2 px-4 py-2.5 text-left transition duration-150 hover:bg-hover" onclick={() => void store.select(run.id)}>
                    <span class="min-w-0 flex-1"><span class="block truncate text-base">{shorten(runTitle(run.request.prompt), 48)}</span><span class="text-xs text-muted">{ago(run.created_at, store.now)}</span></span>
                    <StatusBadge state={run.state} />
                  </button>
                </li>
              {/each}
            </ul>
          </Card>
        {/if}
      </aside>
    </div>
  </Page>
</form>

<Modal bind:open={savingAs} title={tr("newRun.saveAsWorkflow")} icon="workflow" size="sm">
  <p class="text-base text-muted">{team ? tr("newRun.draftAsksTeam") : tr("newRun.draftAsksAgent")}</p>
  <form
    class="mt-4"
    onsubmit={(e) => {
      e.preventDefault();
      void saveAsWorkflow();
    }}
  >
    <Field label={tr("common.name")} hint={slugify(workflowName) ? tr("newRun.shortName", { slug: slugify(workflowName) }) : tr("newRun.useSomeLettersOr")}>
      {#snippet children(f)}<Input id={f.id} bind:value={workflowName} maxlength={80} />{/snippet}
    </Field>
    <div class="mt-4 flex justify-end gap-2">
      <Button type="button" onclick={() => (savingAs = false)}>{tr("common.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={savingBusy || !slugify(workflowName)}>{tr("common.save")}</Button>
    </div>
  </form>
</Modal>
