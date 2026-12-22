<script lang="ts">
  import { appLanguageSet, errorText } from "../../api.ts";
  import { LANGUAGE_NAMES, type Preference, available, locale, preference, rememberPreference, systemLanguage, t } from "../../i18n/index.ts";
  import { theme } from "../../stores/theme.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import type { Mode } from "../../theme.ts";
  import { Icon, Select } from "../../ui/index.ts";
  import SettingRow from "./SettingRow.svelte";

  const themes: { mode: Mode; name: string; halves: ("light" | "dark")[] }[] = [
    { mode: "light", name: t("theme.light"), halves: ["light"] },
    { mode: "dark", name: t("theme.dark"), halves: ["dark"] },
    { mode: "system", name: t("shell.theme.system"), halves: ["light", "dark"] },
  ];
  const onMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent);

  // A new language reloads the window: the engine runs in the program, so tasks carry on.
  let language = $state<Preference>(preference());
  async function useLanguage(next: Preference) {
    language = next;
    const shown = rememberPreference(next);
    try {
      await appLanguageSet(next === "system" ? null : next);
    } catch (e) {
      toast.err(errorText(e));
    }
    if (shown !== locale()) location.reload();
  }
</script>

<section aria-labelledby="settings-look-title">
  <h2 id="settings-look-title" class="mb-3 text-xl font-semibold">{t("settings.look")}</h2>
  <div class="rounded-2xl border border-line bg-panel shadow-card">
    <div id="settings-theme" tabindex="-1" class="px-5 py-4">
      <p class="mb-3 text-md font-medium">{t("settings.theme")}</p>
      <div role="radiogroup" aria-label={t("settings.theme")} class="grid grid-cols-3 gap-3">
        {#each themes as option (option.mode)}
          <button type="button" role="radio" aria-checked={theme.mode === option.mode} onclick={() => theme.set(option.mode)} class="group flex flex-col justify-start text-left">
            <span class="flex h-20 overflow-hidden rounded-xl border {theme.mode === option.mode ? 'border-accent-ink ring-2 ring-accent-soft' : 'border-line group-hover:border-line-strong'}" aria-hidden="true">
              {#each option.halves as half (half)}
                <span data-theme={half} class="flex flex-1 p-3" style="background: var(--bg)"><span class="w-full rounded-md border" style="background: var(--panel); border-color: var(--line)"></span></span>
              {/each}
            </span>
            <span class="mt-2 flex items-center gap-1.5 text-md font-medium">{option.name}{#if theme.mode === option.mode}<Icon name="check" size={14} class="text-accent-ink" />{/if}</span>
          </button>
        {/each}
      </div>
    </div>
    <div class="border-t border-line-soft">
      <SettingRow id="settings-language" title={t("settings.language")} hint={onMac ? `${t("settings.languageShort")} ${t("settings.languageMacNote")}` : t("settings.languageShort")}>
        <Select class="w-56" aria-label={t("settings.language")} value={language} onchange={(e) => void useLanguage(e.currentTarget.value as Preference)}>
          <option value="system">{t("settings.languageSystem", { name: LANGUAGE_NAMES[systemLanguage()] })}</option>
          {#each available() as code (code)}<option value={code} lang={code}>{LANGUAGE_NAMES[code]}</option>{/each}
        </Select>
      </SettingRow>
    </div>
  </div>
</section>
