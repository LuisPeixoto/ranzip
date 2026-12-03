// The accounts of the model providers. A change to them or to `providers.toml` is used at once, so what the screens show is read
// again. Secrets never pass through here: a form sends them straight to the keychain.
import { type AccountRow, errorText, listAccounts, reloadProviders, removeAccount, renameAccount, revokeAccountCommand, useAccount } from "../api.ts";
import { store } from "./runs.svelte.ts";

class ProviderAccounts {
  accounts = $state<AccountRow[]>([]);
  error = $state<string | null>(null);
  busy = $state(false);

  async refresh(): Promise<void> {
    try {
      this.accounts = await listAccounts();
      this.error = null;
    } catch (e) {
      this.error = errorText(e);
    }
  }

  forProvider(name: string): AccountRow[] {
    return this.accounts.filter((a) => a.provider === name);
  }

  private async run(work: () => Promise<void>): Promise<boolean> {
    this.busy = true;
    try {
      await work();
      await this.changed();
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  use = (id: string) => this.run(() => useAccount(id));
  rename = (id: string, label: string) => this.run(() => renameAccount(id, label));
  remove = (id: string) => this.run(() => removeAccount(id));
  revoke = (id: string) => this.run(() => revokeAccountCommand(id));

  /** A provider, an account or the catalogue changed: read the accounts, the providers and the models again. */
  async changed(): Promise<void> {
    await Promise.all([this.refresh(), store.refreshProviders()]);
  }

  /** Open the screen with what is in `providers.toml` now, also when it was edited outside the app. */
  async open(): Promise<void> {
    try {
      if (await reloadProviders()) await store.refreshProviders();
    } catch (e) {
      this.error = errorText(e);
      return;
    }
    await this.refresh();
  }
}

export const providerAccounts = new ProviderAccounts();
