// The work the agents do in rounds (ADR-0092), shared by the Work screen, the sidebar and the Inbox. The list is read slowly while
// nothing shows it (for the count of what waits for a person) and quickly while the screen does; the piece of work that is open is read
// whole each time. Every answer a person gives here carries the fingerprint of what was shown.
import {
  type Envelope,
  type WorkChanges,
  type WorkEvent,
  type WorkRow,
  type WorkView,
  errorText,
  workAnswer,
  workChanges,
  workContinue,
  workDeliver,
  workDiscard,
  workEvents,
  workExtend,
  workGet,
  workPatch,
  workPause,
  workStop,
  works as listWorks,
} from "../api.ts";
import { Refs } from "../refs.ts";
import { toast } from "./toast.svelte.ts";
import { waitingCount } from "../work.ts";

/** How often the list is read while the screen shows it, and while it does not, in milliseconds. */
const SHOWN = 2_500;
const HIDDEN = 15_000;

export type WorkFilter = "open" | "all";

class WorkStore {
  rows = $state<WorkRow[]>([]);
  filter = $state<WorkFilter>("open");
  selected = $state<string | null>(null);
  view = $state<WorkView | null>(null);
  events = $state<WorkEvent[]>([]);
  changes = $state<WorkChanges | null>(null);
  /** The patch of the file a person opened in the changes, and which file it is. */
  patch = $state<{ file: string; text: string; truncated: boolean } | null>(null);
  loading = $state(true);
  /** An action is on its way: nothing is answered or started twice. */
  busy = $state(false);
  /** Set when a link asks for one piece of work, read once. */
  asked = $state<string | null>(null);

  #timer: ReturnType<typeof setTimeout> | null = null;
  #started = false;
  #failures = 0;
  /** The places that show the screen: nothing is read quickly when there is none. */
  #places = new Refs(
    () => this.#reschedule(0),
    () => this.#reschedule(HIDDEN),
  );

  /** How many pieces of work wait for a person. */
  get waiting(): number {
    return waitingCount(this.rows);
  }

  /** What is shown in the list. */
  get shown(): WorkRow[] {
    return this.filter === "open" ? this.rows.filter((r) => r.status === "planned" || r.status === "running" || r.status === "waiting_you" || r.status === "paused") : this.rows;
  }

  /** Start reading the list in the background. Called once, when the app starts. */
  start(): void {
    if (this.#started) return;
    this.#started = true;
    void this.refresh();
  }

  /** The screen shows the work: it is read now and kept fresh while shown. Returns the way to say it is no longer shown. */
  acquire(): () => void {
    this.start();
    return this.#places.take(Promise.resolve());
  }

  stop(): void {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    this.#started = false;
  }

  #reschedule(after: number): void {
    if (!this.#started) return;
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.refresh(), after);
  }

  async refresh(): Promise<void> {
    try {
      // Everything is read, and the list filters: a piece of work that ended is still there to be opened.
      this.rows = await listWorks(false);
      if (this.selected) await this.#readOpen(this.selected);
      this.#failures = 0;
    } catch (error) {
      if (this.#failures++ === 0) toast.err(errorText(error));
    }
    this.loading = false;
    this.#reschedule(this.#places.count > 0 ? SHOWN : HIDDEN);
  }

  async #readOpen(id: string): Promise<void> {
    const [view, events] = await Promise.all([workGet(id), workEvents(id, 0)]);
    if (this.selected !== id) return;
    this.view = view;
    this.events = events;
  }

  /** Open a piece of work, or the list with `null`. */
  async select(id: string | null): Promise<void> {
    this.selected = id;
    this.view = null;
    this.events = [];
    this.changes = null;
    this.patch = null;
    if (!id) return;
    try {
      await this.#readOpen(id);
    } catch (error) {
      toast.err(errorText(error));
    }
  }

  /** Run an action on a piece of work, say what came of it, and read again. */
  async #act(done: string | null, action: () => Promise<unknown>): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    try {
      await action();
      if (done) toast.ok(done);
      await this.refresh();
      return true;
    } catch (error) {
      toast.err(errorText(error));
      return false;
    } finally {
      this.busy = false;
    }
  }

  pause = (id: string, done: string) => this.#act(done, () => workPause(id));
  stopWork = (id: string, done: string) => this.#act(done, () => workStop(id));
  resume = (id: string, done: string) => this.#act(done, () => workContinue(id));
  discard = (id: string, done: string) => this.#act(done, () => workDiscard(id));
  /** The answer to a question, with the fingerprint of the question that was shown. */
  answer = (id: string, question: number, hash: string, text: string, done: string) => this.#act(done, () => workAnswer(id, question, hash, text));
  extend = (id: string, envelope: Envelope, done: string) => this.#act(done, () => workExtend(id, envelope));

  /** Add the branch to the person's repository. Resolves with its name, or null when it failed (and said why). */
  async deliver(id: string): Promise<string | null> {
    if (this.busy) return null;
    this.busy = true;
    try {
      const branch = await workDeliver(id);
      await this.refresh();
      return branch;
    } catch (error) {
      toast.err(errorText(error));
      return null;
    } finally {
      this.busy = false;
    }
  }

  /** What the work changed so far, file by file. */
  async loadChanges(id: string): Promise<void> {
    try {
      this.changes = await workChanges(id);
    } catch (error) {
      this.changes = null;
      toast.err(errorText(error));
    }
  }

  async loadPatch(id: string, file: string): Promise<void> {
    try {
      const patch = await workPatch(id, file);
      this.patch = { file, text: patch.text, truncated: patch.truncated };
    } catch (error) {
      toast.err(errorText(error));
    }
  }
}

export const work = new WorkStore();
