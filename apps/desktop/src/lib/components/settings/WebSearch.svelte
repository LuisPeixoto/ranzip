<script lang="ts">
  import { type ConnectionRow, connectionAdd, connectionRemove, connectionsList, connectionTest, errorText } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Badge, Button, Card, Field, Input, Segmented } from "../../ui/index.ts";

  /** The service the work looks things up with (ADR-0095): a connection to the host of its API, with the key in the keychain. The
   * key is typed once and never shown again; a piece of work uses the service only if its envelope lists the host. */
  const SERVICES = [
    { id: "brave", host: "api.search.brave.com", settings: { auth: "header", header: "X-Subscription-Token" } },
    { id: "tavily", host: "api.tavily.com", settings: { auth: "bearer" } },
  ] as const;

  let connections = $state<ConnectionRow[]>([]);
  let choice = $state<string>("brave");
  let key = $state("");
  let busy = $state(false);

  const label = (id: string) => (id === "brave" ? t("settings.webSearch.brave") : t("settings.webSearch.tavily"));
  const connected = $derived(
    SERVICES.flatMap((s) => connections.filter((c) => c.kind === "http" && String(c.settings.host ?? "").toLowerCase() === s.host).map((c) => ({ ...s, row: c }))),
  );

  async function load() {
    try {
      connections = await connectionsList();
    } catch (error) {
      toast.err(errorText(error));
    }
  }
  $effect(() => {
    void load();
  });

  async function connect() {
    const service = SERVICES.find((s) => s.id === choice);
    if (!service || !key.trim() || busy) return;
    busy = true;
    try {
      await connectionAdd({ kind: "http", name: label(service.id), settings: { host: service.host, ...service.settings }, secret: key.trim() });
      key = "";
      toast.ok(t("settings.webSearch.connectedDone"));
      await load();
    } catch (error) {
      toast.err(errorText(error));
    } finally {
      busy = false;
    }
  }

  async function test(name: string) {
    busy = true;
    try {
      const result = await connectionTest(name);
      if (result.ok) toast.ok(t("settings.webSearch.tested"));
      else toast.err(result.note);
    } catch (error) {
      toast.err(errorText(error));
    } finally {
      busy = false;
    }
  }

  async function remove(name: string) {
    busy = true;
    try {
      await connectionRemove(name);
      toast.ok(t("settings.webSearch.removed"));
      await load();
    } catch (error) {
      toast.err(errorText(error));
    } finally {
      busy = false;
    }
  }
</script>

<Card title={t("settings.webSearch.title")} icon="globe">
  <p class="mb-3 text-base text-muted">{t("settings.webSearch.intro")}</p>
  {#if connected.length > 0}
    <ul class="divide-y divide-line-soft rounded-xl border border-line">
      {#each connected as c (c.row.id)}
        <li class="flex flex-wrap items-center gap-3 px-3 py-2.5">
          <span class="min-w-0 flex-1">
            <span class="flex items-center gap-2 text-base font-medium">{c.row.name}<Badge tone={c.row.has_secret ? "ok" : "warn"}>{c.row.has_secret ? t("settings.webSearch.keyKept") : t("settings.webSearch.noKey")}</Badge></span>
            <span class="mono mt-0.5 block text-xs text-muted">{t("settings.webSearch.host", { host: c.host })}</span>
          </span>
          <Button size="sm" disabled={busy} onclick={() => void test(c.row.name)}>{t("settings.webSearch.test")}</Button>
          <Button size="sm" variant="ghost" icon="trash" disabled={busy} onclick={() => void remove(c.row.name)}>{t("settings.webSearch.remove")}</Button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="mb-3 text-sm text-muted">{t("settings.webSearch.none")}</p>
  {/if}
  <div class="mt-4 flex max-w-md flex-col gap-3">
    <Field label={t("settings.webSearch.service")}>
      {#snippet children()}<Segmented options={SERVICES.map((s) => ({ value: s.id, label: label(s.id) }))} bind:value={choice} label={t("settings.webSearch.service")} />{/snippet}
    </Field>
    <Field label={t("settings.webSearch.key")} hint={t("settings.webSearch.keyHint")}>
      {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} type="password" autocomplete="off" mono bind:value={key} />{/snippet}
    </Field>
    <div><Button variant="primary" icon="plug" disabled={!key.trim() || busy} onclick={() => void connect()}>{t("settings.webSearch.connect")}</Button></div>
  </div>
</Card>
