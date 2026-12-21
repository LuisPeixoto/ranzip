<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { errorText, telemetrySetHeader } from "../../api.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Card, Field, Input, Segmented, Select, ToggleRow } from "../../ui/index.ts";

  const LOCAL = "http://127.0.0.1:4318";
  // A header name of the protocol, the same in every language.
  const AUTH_HEADER = "authorization";

  let endpoint = $state("");
  let headerName = $state("");
  // Never filled from what is saved: the value lives in the system keychain and is not sent back. Typing one replaces it.
  let headerValue = $state("");
  let destination = $state("local");
  let loaded = $state(false);
  let saving = $state(false);

  $effect(() => {
    const saved = settingsStore.value;
    if (saved && !loaded) {
      endpoint = saved.telemetry.endpoint ?? "";
      headerName = saved.telemetry.header ?? "";
      destination = endpoint === "" || endpoint === LOCAL ? "local" : "other";
      loaded = true;
    }
  });

  const savedEndpoint = $derived(settingsStore.value?.telemetry.endpoint ?? "");
  const savedHeader = $derived(settingsStore.value?.telemetry.header ?? "");
  const on = $derived(savedEndpoint !== "");
  const changed = $derived(endpoint.trim() !== savedEndpoint || headerName.trim() !== savedHeader || headerValue !== "");
  const headerIncomplete = $derived(headerName.trim() !== "" && headerValue === "" && savedHeader === "");
  const auth = $derived(headerName === "" ? "none" : headerName === "authorization" ? "authorization" : "custom");

  async function save() {
    saving = true;
    try {
      // The header first: it is kept in the keychain, and the address then starts the export with it.
      if (headerName.trim() === "" || headerValue !== "") {
        await telemetrySetHeader(headerName.trim() === "" ? null : headerName.trim(), headerValue === "" ? null : headerValue);
        headerValue = "";
      }
      await settingsStore.save((s) => ({ ...s, telemetry: { ...s.telemetry, endpoint: endpoint.trim() === "" ? null : endpoint.trim() } }));
      toast.ok(endpoint.trim() === "" ? t("settings.telemetryIsOff") : t("settings.telemetryIsOn"));
    } catch (e) {
      toast.err(errorText(e));
      await settingsStore.load();
    } finally {
      saving = false;
    }
  }

  async function turnOff() {
    endpoint = "";
    headerName = "";
    headerValue = "";
    await save();
  }

  // Turning it on at this computer is enough to start; another address is written first, and sent only when the person says so.
  let wanted = $state(false);
  const open = $derived(on || wanted);
  async function toggle(next: boolean) {
    wanted = next;
    if (!next) return void (on && (await turnOff()));
    if (destination === "local") {
      endpoint = LOCAL;
      await save();
    }
  }

  function chooseDestination(next: string) {
    destination = next;
    if (next === "local") {
      endpoint = LOCAL;
      void save();
    } else if (endpoint === LOCAL) endpoint = "";
  }
</script>

<Card title={t("settings.telemetry")} icon="activity">
  <div class="-mx-4 -mt-3">
    <ToggleRow label={t("settings.sendTelemetry")} description={t("settings.sendWhatHappensInA")} checked={open} disabled={settingsStore.value === null || saving} onchange={(next) => void toggle(next)} />
  </div>
  {#if open}
    <p class="mt-2 mb-2 text-base font-medium">{t("settings.collectorAddress")}</p>
    <Segmented
      label={t("settings.collectorAddress")}
      class="max-w-md"
      bind:value={() => destination, chooseDestination}
      options={[
        { value: "local", label: t("settings.thisComputer") },
        { value: "other", label: t("settings.anotherAddress") },
      ]}
    />
    <div class="mt-3 flex flex-wrap items-start gap-4">
      {#if destination === "other"}
        <div class="min-w-64 flex-1">
          <Field label={t("common.address")} hint={t("settings.httpsOrHttpOn")}>
            {#snippet children(f)}<Input id={f.id} mono bind:value={endpoint} placeholder="https://otel.example.com:4318" />{/snippet}
          </Field>
        </div>
      {/if}
      <div class="w-56">
        <Field label={t("settings.authentication")} hint={savedHeader ? t("settings.keptInTheSystemKeychain") : t("settings.forACollectorThatAsks")}>
          {#snippet children(f)}
            <Select id={f.id} value={auth} onchange={(e) => (headerName = e.currentTarget.value === "none" ? "" : e.currentTarget.value === "authorization" ? "authorization" : "x-api-key")}>
              <option value="none">{t("settings.noAuthentication")}</option>
              <option value="authorization">{AUTH_HEADER}</option>
              <option value="custom">{t("settings.otherHeader")}</option>
            </Select>
          {/snippet}
        </Field>
      </div>
    </div>
    {#if auth !== "none"}
      <div class="mt-3 flex flex-wrap gap-4">
        {#if auth === "custom"}
          <div class="w-56">
            <Field label={t("settings.header")}>{#snippet children(f)}<Input id={f.id} mono bind:value={headerName} />{/snippet}</Field>
          </div>
        {/if}
        <div class="min-w-64 flex-1">
          <Field label={t("settings.headerValue")} hint={savedHeader ? t("settings.leaveEmptyToKeepThe") : undefined}>
            {#snippet children(f)}<Input id={f.id} mono type="password" autocomplete="off" bind:value={headerValue} placeholder={savedHeader ? "••••••••" : t("settings.bearerPlaceholder")} />{/snippet}
          </Field>
        </div>
      </div>
    {/if}
    <div class="mt-4">
      <Callout tone="warn" icon="shield" title={t("settings.thisLeavesYourComputer")}>{t("settings.eachSpanCarriesTheModel")}</Callout>
    </div>
    <div class="mt-4 flex items-center justify-end">
      <Button variant="primary" disabled={!changed || headerIncomplete || saving || endpoint.trim() === ""} loading={saving} onclick={() => void save()}>{t("common.save")}</Button>
    </div>
  {/if}
</Card>
