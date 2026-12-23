// The work the agents do in rounds (ADR-0092), shared by the Work screen, the sidebar and the Inbox. The list is read slowly while
// nothing shows it (for the count of what waits for a person) and quickly while the screen does; the piece of work that is open is read
// whole each time. Every answer a person gives here carries the fingerprint of what was shown.
import {
  type Envelope,
  type OutboxItem,
  type ReleaseChoice,
  type ProofsView,
  type WorkChanges,
  type WorkFinished,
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
  workFinish,
  workGet,
  workOutbox,
  workOutboxDiscard,
  workOutboxSettle,
  workPatch,
  workProofs,
  workRunProofs,
  workAcceptCriterion,
  workAcceptFile,
  workSetProblemAside,
  workPause,
  workReplan,
  workReplanApprove,
  workReplanDrop,
  workRevise,
  workStartBuild,
  workStop,
  workUndoDelivery,
  works as listWorks,
} from "../api.ts";
import { type Sends, outboxItems, sendsToRead } from "../inbox.ts";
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
  /** How the criteria and approved screens stand on proof, and whether the proofs are being run. */
  proofs = $state<ProofsView | null>(null);
  /** The work whose proofs are being run now, if any. */
  provingId = $state<string | null>(null);
  /** Why the proofs of the selected work could not be read, said on the screen and not on every read. */
  proofsError = $state<string | null>(null);
  #proofsLoad = 0;
  #accepting = false;
  /** The patch of the file a person opened in the changes, and which file it is. */
  patch = $state<{ file: string; text: string; truncated: boolean } | null>(null);
  loading = $state(true);
  /** An action is on its way: nothing is answered or started twice. */
  busy = $state(false);
  /** Set when a link asks for one piece of work, read once. */
  asked = $state<string | null>(null);
  /** What the outbox of the open piece of work holds, oldest first, and the reason it could not be read, if it could not. */
  outbox = $state<OutboxItem[]>([]);
  outboxError = $state<unknown>(null);
  /** What the outbox of each finished piece of work holds, for the Inbox: read when the work changed, and while it holds something. */
  #sends = $state<Record<string, Sends & { at: number }>>({});
  /** Set when a link asks for the Review of the work it opens, read once. */
  askedReview = $state(false);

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

  /** What waits in an outbox or is in doubt, by work, for the Inbox. */
  get sends(): Record<string, Sends> {
    return this.#sends;
  }

  /** The Inbox items for what finished work holds in its outbox. */
  get outboxInbox() {
    return outboxItems(this.rows, this.#sends);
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
      await this.#readSends();
      this.#failures = 0;
    } catch (error) {
      if (this.#failures++ === 0) toast.err(errorText(error));
    }
    this.loading = false;
    this.#reschedule(this.#places.count > 0 ? SHOWN : HIDDEN);
  }

  async #readOpen(id: string): Promise<void> {
    // A program that keeps no outbox says so: the Review then has nothing to send, and the rest of the screen is read all the same.
    const [view, events, outbox] = await Promise.all([workGet(id), workEvents(id, 0), workOutbox(id).then((items) => ({ items }), (error: unknown) => ({ error }))]);
    if (this.selected !== id) return;
    this.view = view;
    this.events = events;
    if ("items" in outbox) {
      this.outbox = outbox.items;
      this.outboxError = null;
    } else {
      this.outbox = [];
      this.outboxError = outbox.error;
    }
    this.#sends = { ...this.#sends, [id]: { open: view.outbox_open, doubt: view.outbox_in_doubt, at: view.work.updated_at } };
  }

  /** Read what the outbox of the finished works holds, the few that have to be read, so the Inbox can say. */
  async #readSends(): Promise<void> {
    const ids = sendsToRead(this.rows, this.#sends).filter((id) => id !== this.selected);
    const next: Record<string, Sends & { at: number }> = {};
    const alive = new Set(this.rows.map((r) => r.id));
    for (const [id, found] of Object.entries(this.#sends)) if (alive.has(id)) next[id] = found;
    await Promise.all(
      ids.map(async (id) => {
        try {
          const view = await workGet(id);
          next[id] = { open: view.outbox_open, doubt: view.outbox_in_doubt, at: view.work.updated_at };
        } catch {
          // A work that cannot be read now is read again at the next pass; the Inbox only counts what it knows.
        }
      }),
    );
    this.#sends = next;
  }

  /** Open a piece of work, or the list with `null`. With `review`, its Review is brought into view once it is read. */
  async select(id: string | null, review = false): Promise<void> {
    this.selected = id;
    this.askedReview = review && id !== null;
    this.view = null;
    this.events = [];
    this.changes = null;
    this.proofs = null;
    this.proofsError = null;
    this.patch = null;
    this.outbox = [];
    this.outboxError = null;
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
  /** The person lets a file that was held back as test data be handed over. */
  acceptFile = (id: string, path: string, done: string) => this.#act(done, () => workAcceptFile(id, path));
  /** The person leaves a problem as it is, saying why. */
  setProblemAside = (id: string, problem: number, reason: string, done: string) => this.#act(done, () => workSetProblemAside(id, problem, reason));
  /** The answer to a question, with the fingerprint of the question that was shown. */
  answer = (id: string, question: number, hash: string, text: string, done: string) => this.#act(done, () => workAnswer(id, question, hash, text));
  extend = (id: string, envelope: Envelope, done: string) => this.#act(done, () => workExtend(id, envelope));
  /** Start the build of a new system, with the hash of the review that was shown (ADR-0105). */
  startBuild = (id: string, hash: string, done: string) => this.#act(done, () => workStartBuild(id, hash));
  /** Ask the team to change the requirements, screens or plan. */
  revise = (id: string, request: string, done: string, planOnly = false) => this.#act(done, () => workRevise(id, request, planOnly));
  /** Ask for a change to what is being built; approve or drop the change that waits. */
  replan = (id: string, request: string, done: string) => this.#act(done, () => workReplan(id, request));
  approveReplan = (id: string, hash: string, done: string) => this.#act(done, () => workReplanApprove(id, hash));
  dropReplan = (id: string, done: string) => this.#act(done, () => workReplanDrop(id));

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

  /** Throw away an item that waits (or whose sending failed). */
  discardItem = (id: string, item: string, done: string) => this.#act(done, () => workOutboxDiscard(id, item));
  /** Say whether an item that was being sent when the program stopped had gone out. */
  settleItem = (id: string, item: string, sent: boolean, done: string) => this.#act(done, () => workOutboxSettle(id, item, sent));

  /** The one confirmation at the end: add the branch (when asked and not there yet) and send the items the person chose, each bound to the
   * hash that was shown. Resolves with what came of it, or null when it was refused (and said why). */
  async finish(id: string, deliver: boolean, items: ReleaseChoice[]): Promise<WorkFinished | null> {
    if (this.busy) return null;
    this.busy = true;
    try {
      const done = await workFinish(id, deliver, items);
      await this.refresh();
      return done;
    } catch (error) {
      toast.err(errorText(error));
      // What was done before the refusal (the branch) is on the screen again, not left as it was.
      await this.refresh();
      return null;
    } finally {
      this.busy = false;
    }
  }

  /** Take back the delivery: remove the branch from the repository, if it is still what was delivered. Resolves with the branch's name. */
  async undoDelivery(id: string): Promise<string | null> {
    if (this.busy) return null;
    this.busy = true;
    try {
      const branch = await workUndoDelivery(id);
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

  /** How the work stands on proof. Read again when its last commit changes; a failure to read is said once. */
  async loadProofs(id: string): Promise<void> {
    // Only the last read counts: one that was started earlier and ends later must not put an older view over a newer one.
    const mine = ++this.#proofsLoad;
    try {
      const view = await workProofs(id);
      if (this.selected === id && mine === this.#proofsLoad) {
        this.proofs = view;
        this.proofsError = null;
      }
    } catch (error) {
      if (this.selected === id && mine === this.#proofsLoad) {
        this.proofs = null;
        // Said once, where the proofs are; the next read tries again by itself.
        if (this.proofsError === null) toast.err(errorText(error));
        this.proofsError = errorText(error);
      }
    }
  }

  /** Run every proof now, on the copy as it stands. It can take minutes: the screen says so while it runs. */
  async runProofs(id: string): Promise<void> {
    if (this.provingId !== null) return;
    this.provingId = id;
    const mine = ++this.#proofsLoad;
    try {
      const view = await workRunProofs(id);
      if (this.selected === id) {
        this.proofs = view;
        this.proofsError = null;
        this.#proofsLoad = Math.max(this.#proofsLoad, mine);
      }
    } catch (error) {
      toast.err(errorText(error));
    } finally {
      this.provingId = null;
    }
  }

  /** The person accepts, by name, a criterion no machine can prove. */
  async acceptCriterion(id: string, criterion: string, done: string): Promise<void> {
    // One click is one acceptance: a second before the first ends is not another.
    if (this.#accepting) return;
    this.#accepting = true;
    try {
      const view = await workAcceptCriterion(id, criterion);
      if (this.selected === id) this.proofs = view;
      toast.ok(done);
    } catch (error) {
      toast.err(errorText(error));
    } finally {
      this.#accepting = false;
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
