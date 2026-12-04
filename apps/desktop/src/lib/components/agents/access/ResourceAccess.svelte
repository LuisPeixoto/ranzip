<script lang="ts">
  import { type Family, type Resource, folders, resources, withAccess, withFolder, without, withoutFolder } from "../../../access.ts";
  import type { AccessOptions, AgentSpec } from "../../../api.ts";
  import { t } from "../../../i18n/index.ts";
  import { Button, Card, Chip, Field, Select, Switch } from "../../../ui/index.ts";
  import EntryField from "./EntryField.svelte";

  let { spec, options, onchange }: { spec: AgentSpec; options: AccessOptions; onchange: (next: AgentSpec) => void } = $props();

  const known = $derived(options.catalog.tools.map((tool) => tool.id));
  const databases = $derived(options.connections.filter((c) => c.kind === "postgres" || c.kind === "sqlite"));
  const others = $derived(options.agents.filter((a) => a.name !== spec.slug));
  // The less common families start open when the definition already uses one of them.
  const RARE: Family[] = ["jira", "chat", "project", "git", "git-push", "org"];
  let asked = $state<boolean | null>(null);
  const more = $derived(asked ?? RARE.some((family) => resources(spec, family).length > 0));
  let dbWrite = $state(false);
  let projectWrite = $state(false);

  const named = (r: Resource, name = r.name) => (r.write ? t("access.resources.write", { name }) : t("access.resources.read", { name }));
  const chips = (family: Family, label: (r: Resource) => string = named) => resources(spec, family).map((r) => ({ key: r.entry, label: label(r) }));
  const bare = (r: Resource) => r.name;
  const remove = (entry: string) => onchange(without(spec, "access", entry));
  const add = (entry: string) => onchange(withAccess(spec, entry));
  const suffix = (write: boolean) => (write ? ":write" : "");

  function pick(event: Event, entry: (value: string) => string) {
    const select = event.target as HTMLSelectElement;
    if (select.value) add(entry(select.value));
    select.value = "";
  }
  function code(language: string, on: boolean) {
    if (on) add(`code:${language}`);
    else remove(`code:${language}`);
  }
</script>

{#snippet chosen(list: { key: string; label: string }[])}
  {#if list.length}
    <div class="flex flex-wrap gap-1.5">
      {#each list as chip (chip.key)}<Chip selected onremove={() => remove(chip.key)}>{chip.label}</Chip>{/each}
    </div>
  {/if}
{/snippet}

<Card title={t("access.resources.title")} icon="globe">
  <div class="space-y-4">
    <EntryField label={t("access.resources.sites")} hint={t("access.resources.sitesHint")} placeholder="api.example.com" chips={chips("http", bare)} entry={(text) => `http:${text}`} onadd={add} onremove={remove} />
    <EntryField
      label={t("access.resources.folders")}
      hint={t("access.resources.foldersHint")}
      placeholder="docs/*"
      writable
      chips={folders(spec).map((f) => ({ key: f.pattern, label: f.write ? t("access.resources.write", { name: f.pattern }) : t("access.resources.read", { name: f.pattern }) }))}
      entry={(text) => `read:${text}`}
      onadd={(_, text, write) => onchange(withFolder(spec, text, write, known))}
      onremove={(pattern) => onchange(withoutFolder(spec, pattern, known))}
    />
    <EntryField label={t("access.resources.repos")} hint={t("access.resources.reposHint")} placeholder="acme/api" writable chips={chips("repo")} entry={(text, write) => `repo:${text}${suffix(write)}`} onadd={add} onremove={remove} />

    <div class="grid gap-4 sm:grid-cols-2">
      <Field label={t("access.resources.databases")} hint={databases.length ? undefined : t("access.resources.noDatabase")}>
        {#snippet children(f)}
          {@render chosen(chips("db"))}
          <div class="flex flex-wrap items-center gap-2">
            <Select id={f.id} class="min-w-0 flex-1" disabled={!databases.length} onchange={(e) => pick(e, (name) => `db:${name}${suffix(dbWrite)}`)}>
              <option value="">{t("access.resources.addDatabase")}</option>
              {#each databases as d (d.name)}<option value={d.name}>{d.name}</option>{/each}
            </Select>
            <Switch bind:checked={dbWrite}>{t("access.resources.mayWrite")}</Switch>
          </div>
        {/snippet}
      </Field>
      <Field label={t("access.resources.agents")}>
        {#snippet children(f)}
          {@render chosen(chips("agent", (r) => (r.name === "*" ? t("access.resources.anyAgent") : r.name)))}
          <Select id={f.id} onchange={(e) => pick(e, (slug) => `agent:${slug}`)}>
            <option value="">{t("access.resources.addAgent")}</option>
            <option value="*">{t("access.resources.anyAgent")}</option>
            {#each others as a (a.name)}<option value={a.name}>{a.label}</option>{/each}
          </Select>
        {/snippet}
      </Field>
    </div>

    <div class="flex flex-wrap items-center gap-x-5 gap-y-2" role="group" aria-label={t("access.resources.code")}>
      <span class="text-sm font-medium">{t("access.resources.code")}</span>
      <Switch checked={spec.access.includes("code:python")} onchange={(e) => code("python", (e.target as HTMLInputElement).checked)}>{t("access.resources.python")}</Switch>
      <Switch checked={spec.access.includes("code:javascript")} onchange={(e) => code("javascript", (e.target as HTMLInputElement).checked)}>{t("access.resources.javascript")}</Switch>
    </div>

    <Button variant="ghost" size="sm" iconRight={more ? "chevron-up" : "chevron-down"} aria-expanded={more} onclick={() => (asked = !more)}>{more ? t("access.resources.less") : t("access.resources.more")}</Button>
    {#if more}
      <EntryField label={t("access.resources.jira")} hint={t("access.resources.jiraHint")} placeholder="ENG" writable chips={chips("jira")} entry={(text, write) => `jira:${text}${suffix(write)}`} onadd={add} onremove={remove} />
      <EntryField label={t("access.resources.chat")} hint={t("access.resources.chatHint")} placeholder="slack:#alerts" writable chips={chips("chat")} entry={(text, write) => `chat:${text}${suffix(write)}`} onadd={add} onremove={remove} />
      <Field label={t("access.resources.projects")}>
        {#snippet children(f)}
          {@render chosen(chips("project"))}
          <div class="flex flex-wrap items-center gap-2">
            <Select id={f.id} class="min-w-0 flex-1" onchange={(e) => pick(e, (key) => `project:${key}${suffix(projectWrite)}`)}>
              <option value="">{t("access.resources.addProject")}</option>
              {#each options.projects as p (p.name)}<option value={p.name}>{p.name} · {p.label}</option>{/each}
            </Select>
            <Switch bind:checked={projectWrite}>{t("access.resources.mayWrite")}</Switch>
          </div>
        {/snippet}
      </Field>
      <EntryField label={t("access.resources.git")} hint={t("access.resources.gitHint")} placeholder="feat/*" writable chips={chips("git")} entry={(text, write) => `git:${text}${suffix(write)}`} onadd={add} onremove={remove} />
      <EntryField label={t("access.resources.gitPush")} hint={t("access.resources.gitPushHint")} placeholder="origin/feat/*" chips={chips("git-push", bare)} entry={(text) => `git-push:${text}`} onadd={add} onremove={remove} />
      <Switch checked={spec.access.includes("org:team")} onchange={(e) => ((e.target as HTMLInputElement).checked ? add("org:team") : remove("org:team"))}>{t("access.resources.org")}</Switch>
    {/if}
  </div>
</Card>
