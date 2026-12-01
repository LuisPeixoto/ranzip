// The accounts of the model providers and what the app says about changes to `providers.toml`: they are read when the app starts, so
// a change that touches the file asks for a restart. Secrets never pass through here: a form sends them straight to the keychain.
import { type AccountRow, errorText, listAccounts, removeAccount, renameAccount, revokeAccountCommand, useAccount } from "../api.ts";

class ProviderAccounts {
  accounts = $state<AccountRow[]>([]);
  /** A change was made that is used after the app starts again. */
  restartNeeded = $state(false);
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
      await this.refresh();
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

  /** Something in `providers.toml` changed. */
  needRestart(): void {
    this.restartNeeded = true;
  }
}

export const providerAccounts = new ProviderAccounts();
