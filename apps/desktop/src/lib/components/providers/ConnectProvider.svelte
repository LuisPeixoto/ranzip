<script lang="ts">
  import { type ConnectInput, type ServiceRow, connectProvider, errorText, removedProviders, restoreProvider, searchServices } from "../../api.ts";
  import { methodText } from "../../connectMethods.ts";
  import { t, said } from "../../i18n/index.ts";
  import { providerName } from "../../newRun.ts";
  import { providerAccounts } from "../../stores/providers.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Badge, Button, Callout, Field, Icon, Input, Modal, Segmented, Select, Switch } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** `provider` adds an account to a provider that exists; without it a service is chosen from the catalogue. */
  let { open = $bindable(false), provider = null, onconnected }: { open?: boolean; provider?: string | null; onconnected?: () => void } = $props();

  const KINDS_FOR_ACCOUNT = ["key", "env", "command"];

  let query = $state("");
  let found = $state<{ total: number; as_of: string; note: string | null; rows: ServiceRow[] } | null>(null);
  let picked = $state<ServiceRow | null>(null);
  let method = $state("key");
  let label = $state("default");
  let name = $state("");
  let settings = $state<Record<string, string>>({});
  let secret = $state("");
  let variable = $state("");
  let command = $state("");
  let tenant = $state("");
  let clientId = $state("");
  let profile = $state("");
  let roleArn = $state("");
  let tokenFile = $state("");
  let awsId = $state("");
  let awsSecret = $state("");
  let awsToken = $state("");
  let fileText = $state("");
  let activate = $state(false);
  let approving = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  /** Built-in providers that were removed, offered to be brought back. */
  let removed = $state<string[]>([]);

  onOpen(
    () => open,
    () => {
      if (provider) return;
      removedProviders()
        .then((names) => (removed = names))
        .catch((e) => (error = errorText(e)));
    },
  );

  async function bringBack(name: string) {
    busy = true;
    error = null;
    try {
      await restoreProvider(name);
      await providerAccounts.changed();
      toast.ok(t("connect.providerBack", { name: providerName(name) }));
      open = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const methods = $derived(provider ? KINDS_FOR_ACCOUNT : (picked?.methods ?? []));
  const target = $derived(provider ?? picked?.id ?? "");

  $effect(() => {
    if (!open || provider) return;
    const text = query;
    const timer = setTimeout(async () => {
      try {
        found = await searchServices(text);
      } catch (e) {
        error = errorText(e);
      }
    }, 150);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (open) return;
    // A closed dialog forgets what was typed, so a secret does not wait in memory for the next time.
    secret = awsSecret = awsToken = fileText = "";
    approving = null;
    error = null;
  });

  function settingHint(key: string, label: string): string {
    if (key === "region") return t("connect.regionHint");
    return t("connect.settingHint", { name: label });
  }

  function choose(service: ServiceRow) {
    picked = service;
    // The list scrolls to what was chosen, so a service that was picked from outside the visible part is not lost.
    queueMicrotask(() => document.querySelector<HTMLElement>(`[data-service="${service.id}"]`)?.scrollIntoView({ block: "nearest" }));
    settings = {};
    method = service.methods[0] === "none" ? "none" : (service.methods[0] ?? "key");
    approving = null;
    error = null;
  }

  function input(approve: boolean): ConnectInput {
    return {
      provider,
      service: target,
      method,
      name: name || null,
      label: label || "default",
      activate,
      approve,
      settings,
      secret: secret || null,
      variable: variable || null,
      command: command || null,
      profile: profile || null,
      tenant: tenant || null,
      client_id: clientId || null,
      role_arn: roleArn || null,
      token_file: tokenFile || null,
      aws_access_key_id: awsId || null,
      aws_secret_access_key: awsSecret || null,
      aws_session_token: awsToken || null,
      file_text: fileText || null,
    };
  }

  async function submit(approve = false) {
    busy = true;
    error = null;
    try {
      const outcome = await connectProvider(input(approve));
      if (outcome.status === "needs_approval") {
        approving = outcome.command;
        return;
      }
      await providerAccounts.changed();
      toast.ok(t("connect.providerReady", { name: outcome.provider }));
      open = false;
      onconnected?.();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const ready = $derived(
    !!target &&
      !busy &&
      (method === "none" ||
        method === "azure-cli" ||
        method === "program" ||
        (method === "key" && !!secret.trim()) ||
        (method === "env" && !!variable.trim()) ||
        (method === "command" && !!command.trim()) ||
        (method === "entra" && !!tenant && !!clientId && !!secret.trim()) ||
        (method === "aws-keys" && !!awsId && !!awsSecret) ||
        ((method === "aws-profile" || method === "aws-sso") && !!profile.trim()) ||
        (method === "aws-web-identity" && !!roleArn && !!tokenFile) ||
        (method === "google" && !!fileText.trim())),
  );
</script>

{#snippet detail()}
    {#if provider || (picked && picked.supported)}
      <div class="space-y-3">
        {#if methods.length > 4}
          <Field label={t("connect.howToSignIn")}>
            {#snippet children(ids)}
              <Select id={ids.id} bind:value={method}>
                {#each methods as m (m)}<option value={m}>{methodText(m)}</option>{/each}
              </Select>
            {/snippet}
          </Field>
        {:else if methods.length > 1}
          <Segmented label={t("connect.howToSignIn")} options={methods.map((m) => ({ value: m, label: methodText(m) }))} bind:value={method} />
        {/if}

        {#each picked?.settings ?? [] as s (s.key)}
          <Field label={s.label} hint={settingHint(s.key, s.label)}>
            {#snippet children(ids)}
              <Input id={ids.id} mono bind:value={() => settings[s.key] ?? "", (v) => (settings[s.key] = v)} autocomplete="off" spellcheck={false} />
            {/snippet}
          </Field>
        {/each}

        {#if method === "key" || method === "entra"}
          {#if method === "entra"}
            <Field label={t("connect.tenant")} hint={t("connect.tenantHint")}>
              {#snippet children(ids)}<Input id={ids.id} mono bind:value={tenant} autocomplete="off" spellcheck={false} />{/snippet}
            </Field>
            <Field label={t("connect.applicationId")}>
              {#snippet children(ids)}<Input id={ids.id} mono bind:value={clientId} autocomplete="off" spellcheck={false} />{/snippet}
            </Field>
          {/if}
          <Field label={method === "entra" ? t("connect.clientSecret") : t("connect.key")} hint={t("connect.keptInTheKeychain")}>
            {#snippet children(ids)}<Input id={ids.id} type="password" mono icon="lock" bind:value={secret} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
        {:else if method === "env"}
          <Field label={t("connect.variable")} hint={t("connect.variableHint")}>
            {#snippet children(ids)}<Input id={ids.id} mono icon="terminal" bind:value={variable} placeholder="MY_API_KEY" autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
        {:else if method === "command"}
          <Field label={t("connect.command")} hint={t("connect.commandHint")}>
            {#snippet children(ids)}<Input id={ids.id} mono icon="terminal" bind:value={command} placeholder={t("connect.commandPlaceholder")} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
        {:else if method === "aws-keys"}
          <Field label={t("connect.accessKeyId")}>
            {#snippet children(ids)}<Input id={ids.id} mono bind:value={awsId} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
          <Field label={t("connect.secretAccessKey")} hint={t("connect.keptInTheKeychain")}>
            {#snippet children(ids)}<Input id={ids.id} type="password" mono icon="lock" bind:value={awsSecret} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
          <Field label={t("connect.sessionToken")} hint={t("connect.sessionTokenHint")}>
            {#snippet children(ids)}<Input id={ids.id} type="password" mono bind:value={awsToken} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
        {:else if method === "aws-profile" || method === "aws-sso"}
          <Field label={t("connect.profile")} hint={t("connect.profileHint")}>
            {#snippet children(ids)}<Input id={ids.id} mono icon="user" bind:value={profile} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
        {:else if method === "aws-web-identity"}
          <Field label={t("connect.role")}>
            {#snippet children(ids)}<Input id={ids.id} mono bind:value={roleArn} placeholder="arn:aws:iam::123456789012:role/name" autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
          <Field label={t("connect.tokenFile")}>
            {#snippet children(ids)}<Input id={ids.id} mono bind:value={tokenFile} autocomplete="off" spellcheck={false} />{/snippet}
          </Field>
        {:else if method === "google"}
          <Field label={t("connect.credentialsFile")} hint={t("connect.credentialsFileHint")}>
            {#snippet children(ids)}
              <textarea id={ids.id} bind:value={fileText} rows="6" spellcheck="false" autocomplete="off" class="mono w-full rounded-lg border border-line bg-panel-2 p-2.5 text-sm text-fg outline-none focus:border-accent-ink focus:bg-panel focus:ring-3 focus:ring-accent-soft"></textarea>
            {/snippet}
          </Field>
        {:else if method === "azure-cli" || method === "program"}
          <p class="text-base text-muted">{method === "program" ? t("connect.programHint") : t("connect.azureCliHint")}</p>
        {:else if method === "none"}
          <p class="text-base text-muted">{t("connect.noSignInNeeded")}</p>
        {/if}

        {#if method !== "program" && method !== "none"}
          <div class="grid gap-3 sm:grid-cols-2">
            <Field label={t("connect.accountName")} hint={t("connect.accountNameHint")}>
              {#snippet children(ids)}<Input id={ids.id} bind:value={label} autocomplete="off" />{/snippet}
            </Field>
            {#if !provider}
              <Field label={t("connect.providerName")} hint={t("connect.providerNameHint")}>
                {#snippet children(ids)}<Input id={ids.id} mono bind:value={name} placeholder={picked?.id} autocomplete="off" spellcheck={false} />{/snippet}
              </Field>
            {/if}
          </div>
          {#if provider}<Switch bind:checked={activate}>{t("connect.useThisNow")}</Switch>{/if}
        {/if}
      </div>
    {/if}

    {#if approving !== null}
      <Callout tone="warn" title={method === "program" ? t("connect.approveProgram") : t("connect.approveCommand")} icon="shield">
        <p class="mb-2 text-sm">{method === "program" ? t("connect.approveProgramWhy") : t("connect.approveCommandWhy")}</p>
        <pre class="selectable mono overflow-x-auto rounded-lg border border-line bg-panel-2 p-2.5 text-sm">{approving}</pre>
        {#snippet actions()}
          <Button onclick={() => (approving = null)}>{t("common.cancel")}</Button>
          <Button variant="primary" icon="check" disabled={busy} onclick={() => submit(true)}>{t("connect.approveThis")}</Button>
        {/snippet}
      </Callout>
    {/if}

    {#if error}<Callout tone="err">{error}</Callout>{/if}
{/snippet}

<Modal bind:open title={provider ? t("connect.addAccountTo", { name: provider }) : t("connect.connectAProvider")} icon="cloud" size="lg">
  <div class="space-y-4">
    {#if !provider}
      <div class="grid items-start gap-5 md:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]">
        <div class="min-w-0 space-y-2">
          <Input icon="search" bind:value={query} placeholder={found ? t("connect.searchServices", { count: found.total }) : t("connect.search")} aria-label={t("connect.search")} />
          {#each removed as name (name)}
            <div class="flex flex-wrap items-center gap-2 rounded-lg border border-dashed border-line px-2.5 py-2">
              <span class="min-w-0 flex-1">
                <span class="block truncate text-base font-medium">{providerName(name)}</span>
                <span class="block text-xs text-muted">{t("connect.removedBuiltIn")}</span>
              </span>
              <Button size="sm" icon="refresh" disabled={busy} onclick={() => bringBack(name)}>{t("connect.bringBack")}</Button>
            </div>
          {/each}
          <ul class="max-h-96 space-y-1 overflow-y-auto pr-1" aria-label={t("connect.services")}>
            {#each found?.rows ?? [] as s (s.id)}
              <li>
                <button
                  type="button"
                  data-service={s.id}
                  aria-pressed={picked?.id === s.id}
                  onclick={() => choose(s)}
                  class="flex w-full items-center gap-2 rounded-lg border px-2.5 py-2 text-left transition duration-150 {picked?.id === s.id ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel hover:border-line-strong'}"
                >
                  <Icon name={s.kind === "claude-code" ? "laptop" : "cloud"} size={14} class="shrink-0 text-muted" />
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-base font-medium">{s.name}</span>
                    <span class="mono block truncate text-xs text-muted">{s.id}</span>
                  </span>
                  {#if !s.supported}<Badge tone="muted">{t("connect.notYet")}</Badge>{/if}
                </button>
              </li>
            {/each}
          </ul>
          {#if found}<p class="text-xs text-muted">{t("connect.catalogueOf", { date: found.as_of })}</p>{/if}
          {#if found?.note}<p class="text-xs text-warn">{said(found.note)}</p>{/if}
        </div>

        <div class="min-w-0 space-y-4">
          {#if !picked}
            <p class="text-base text-muted">{t("connect.chooseAService")}</p>
          {:else if !picked.supported}
            <Callout tone="muted" title={t("connect.notInThisVersion", { name: picked.name })}>{said(picked.reason ?? "")}</Callout>
          {/if}
          {@render detail()}
        </div>
      </div>
    {:else}
      {@render detail()}
    {/if}

  </div>

  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    {#if approving === null}
      <Button variant="primary" icon="check" disabled={!ready} onclick={() => submit(false)}>{provider ? t("connect.addAccount") : t("connect.connect")}</Button>
    {/if}
  {/snippet}
</Modal>
