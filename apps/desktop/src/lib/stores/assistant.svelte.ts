// The conversation with the assistant (ADR-0090), shared by the Assistant screen and the panel of ⌘J: both show the same one.
// It follows the run that is answering, reads the plans it proposed, and passes a person's answer to a plan on, with the
// fingerprint of the plan the card showed.
import { type UnlistenFn } from "@tauri-apps/api/event";

import {
  type AssistantConversation,
  type AssistantReadiness,
  type EraseReport,
  type Plan,
  type PlanView,
  type ThreadRun,
  assistantAsk,
  assistantConversationDelete,
  assistantConversationRename,
  assistantConversations,
  assistantReady,
  assistantThread,
  cancelRun,
  errorText,
  onPlansChanged,
  planDecide,
  planGet,
  planStepDecide,
  planStop,
  plans as listPlans,
  stopLive,
  watchLive,
} from "../api.ts";
import { type AssistantItem, buildAssistantThread } from "../assistantThread.ts";
import { Refs } from "../refs.ts";
import { canSend, openRun } from "../thread.ts";
import { toast } from "./toast.svelte.ts";

/** Where the person is, and what is open there: told to the assistant with the next question, and nothing more. */
export interface Where {
  name: string;
  subject?: string;
}

/** The wait before the first read again, and the longest wait, in milliseconds. */
const FIRST = 700;
const LONGEST = 5_000;

class AssistantStore {
  conversations = $state<AssistantConversation[]>([]);
  /** The conversation in view; `null` is a new one that has no question yet. */
  active = $state<string | null>(null);
  runs = $state<ThreadRun[]>([]);
  /** The plans of the conversation, each with what stands behind its steps. */
  views = $state<PlanView[]>([]);
  live = $state<{ runId: string; text: string; reasoning: string } | null>(null);
  readiness = $state<AssistantReadiness | null>(null);
  /** What is being written to the assistant, kept here so that closing the panel or going to the screen does not lose it. */
  draft = $state("");
  /** The first load has not come back yet. */
  loading = $state(true);
  sending = $state(false);
  /** The plan an answer is on its way for: nothing is answered twice. */
  answering = $state<string | null>(null);

  #cache = new Map<string, PlanView>();
  #timer: ReturnType<typeof setTimeout> | null = null;
  /** The places that show the conversation (the screen, the panel): nothing is read in the background when there is none. */
  #places = new Refs(
    () => {
      this.#delay = FIRST;
      // A model may have been connected since the last time the conversation was shown.
      void this.checkReady();
      void this.refresh();
    },
    () => {
      if (this.#timer) clearTimeout(this.#timer);
      this.#timer = null;
      this.#follow(null);
    },
  );
  /** How long to wait before reading again: it grows while nothing changes, and starts over when something does. */
  #delay = FIRST;
  #failures = 0;
  #watching: string | null = null;
  #unlisten: UnlistenFn | null = null;
  #started = false;

  get items(): AssistantItem[] {
    return buildAssistantThread(this.runs, this.views.map((v) => v.plan), this.live);
  }

  /** Whether the person can send another question now. */
  get ready(): boolean {
    return canSend(this.runs);
  }

  get working(): ThreadRun | null {
    return openRun(this.runs);
  }

  /** What this conversation has cost and done so far, for the side panel. */
  get spent(): number {
    return this.runs.reduce((n, r) => n + r.execution.usage.cost_micros, 0);
  }

  get reads(): number {
    return this.runs.reduce((n, r) => n + r.tool_calls.filter((c) => c.tool !== "plan.propose").length, 0);
  }

  /** The plans that wait for the person: the whole plan, or a step that asks again. */
  get waiting(): PlanView[] {
    return this.views.filter((v) => v.plan.status === "proposed" || v.plan.steps.some((s) => s.status === "waiting"));
  }

  /** The model the conversation's runs used, or else the one the next question would use. */
  get model(): string | null {
    return this.runs.at(-1)?.execution.request.model ?? this.readiness?.model ?? null;
  }

  async init(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    this.#unlisten = await onPlansChanged(() => {
      this.#delay = FIRST;
      void this.refresh();
    }).catch(() => null);
    await Promise.all([this.checkReady(), this.loadConversations()]);
    this.loading = false;
  }

  /** A screen or the panel shows the conversation: it is read now, kept fresh while shown, and checked for whether the assistant can answer.
   * Returns the way to say it is no longer shown. That may be called at any time, even before the first reading came back. */
  acquire(): () => void {
    return this.#places.take(this.init());
  }

  /** Stop listening: the app is closing, or the store is being replaced in a test. */
  stop(): void {
    this.#unlisten?.();
    this.#unlisten = null;
    if (this.#timer) clearTimeout(this.#timer);
    if (this.#watching) void stopLive(this.#watching).catch(() => undefined);
    this.#watching = null;
    this.#started = false;
  }

  async checkReady(): Promise<void> {
    try {
      this.readiness = await assistantReady();
    } catch (error) {
      this.readiness = { model: null, problem: errorText(error) };
    }
  }

  async loadConversations(): Promise<void> {
    try {
      this.conversations = await assistantConversations();
    } catch (error) {
      toast.err(errorText(error));
    }
  }

  /** Open a conversation, or a new one with `null`. */
  async select(conversation: string | null): Promise<void> {
    this.active = conversation;
    this.runs = [];
    this.views = [];
    this.live = null;
    this.#cache.clear();
    this.#delay = FIRST;
    this.#follow(null);
    await this.refresh();
  }

  async refresh(): Promise<void> {
    const conversation = this.active;
    if (!conversation) {
      this.runs = [];
      this.views = [];
      return;
    }
    try {
      const [runs, plans] = await Promise.all([assistantThread(conversation), listPlans(conversation, false)]);
      if (this.active !== conversation) return;
      this.runs = runs;
      await this.#readPlans(conversation, plans);
      this.#failures = 0;
    } catch (error) {
      // One failure is said; the same failure on every read is not said again and again.
      if (this.#failures++ === 0) toast.err(errorText(error));
    }
    if (this.active !== conversation) return;
    this.#follow(this.working?.execution.id ?? null);
    this.#schedule();
  }

  /** Read again only the plans that changed since they were last read. */
  async #readPlans(conversation: string, plans: Plan[]): Promise<void> {
    const views = await Promise.all(
      plans.map(async (plan) => {
        const known = this.#cache.get(plan.id);
        if (known && known.plan.revision === plan.revision && known.plan.status === plan.status) return known;
        const fresh = await planGet(plan.id);
        this.#cache.set(plan.id, fresh);
        return fresh;
      }),
    );
    if (this.active === conversation) this.views = views;
  }

  /** Follow the run that is answering until it is stored, and keep reading while a plan is being applied. */
  #schedule(): void {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    if (this.#places.count === 0) return;
    const applying = this.views.some((v) => v.plan.status === "applying" || v.plan.status === "approved");
    if (this.ready && !applying) {
      void this.loadConversations();
      return;
    }
    this.#timer = setTimeout(() => void this.refresh(), this.#delay);
    this.#delay = Math.min(Math.round(this.#delay * 1.5), LONGEST);
  }

  #follow(id: string | null): void {
    if (this.#watching && this.#watching !== id) {
      void stopLive(this.#watching).catch(() => undefined);
      this.#watching = null;
      this.live = null;
    }
    if (id && this.#watching !== id) {
      this.#watching = id;
      this.live = { runId: id, text: "", reasoning: "" };
      void watchLive(id, (batch) => {
        if (this.#watching !== id) return;
        this.live = {
          runId: id,
          text: batch.reset ? batch.text : (this.live?.text ?? "") + batch.text,
          reasoning: batch.reset ? batch.reasoning : (this.live?.reasoning ?? "") + batch.reasoning,
        };
      }).catch(() => undefined);
    }
  }

  /** Ask. Returns whether it was sent, so the box keeps what the person wrote when it was not. */
  async send(text: string, where: Where | null, attachments: string[] = []): Promise<boolean> {
    this.sending = true;
    const before = this.active;
    try {
      const run = await assistantAsk({
        prompt: text,
        conversation: before ?? undefined,
        screen: where ?? undefined,
        attachments,
      });
      // If the person went to another conversation meanwhile, they stay there: this one goes on without them.
      if (this.active === before) this.active = run.conversation ?? this.active;
      this.#delay = FIRST;
      await this.refresh();
      void this.loadConversations();
      return true;
    } catch (error) {
      toast.err(errorText(error));
      void this.checkReady();
      return false;
    } finally {
      this.sending = false;
    }
  }

  /** Name a conversation, or with an empty name go back to its first question. Returns whether it was done. */
  async rename(conversation: string, title: string): Promise<boolean> {
    try {
      await assistantConversationRename(conversation, title);
      await this.loadConversations();
      return true;
    } catch (error) {
      toast.err(errorText(error));
      return false;
    }
  }

  /** Delete a conversation with its runs and plans. One that is still answering is stopped first. Returns the report, or null when it
   * was refused (and said why). */
  async remove(conversation: string): Promise<EraseReport | null> {
    try {
      const going = this.conversations.find((c) => c.conversation === conversation)?.going ?? false;
      const report = await assistantConversationDelete(conversation, going);
      if (this.active === conversation) await this.select(null);
      await this.loadConversations();
      return report;
    } catch (error) {
      toast.err(errorText(error));
      return null;
    }
  }

  /** Delete every conversation, one at a time: one that cannot be deleted now (a plan of it is being applied) is left and counted. */
  async removeAll(): Promise<{ deleted: number; kept: number }> {
    let deleted = 0;
    let kept = 0;
    for (const c of [...this.conversations]) {
      try {
        const report = await assistantConversationDelete(c.conversation, c.going);
        if (report.deleted.length > 0) deleted += 1;
        else kept += 1;
      } catch {
        kept += 1;
      }
    }
    await this.select(null);
    await this.loadConversations();
    return { deleted, kept };
  }

  /** Stop the run that is answering: a way out of one that is stuck, or that the person no longer wants. */
  async stopAnswer(): Promise<void> {
    const id = this.working?.execution.id;
    if (!id) return;
    try {
      await cancelRun(id);
    } catch (error) {
      toast.err(errorText(error));
    }
    await this.refresh();
  }

  /** Answer a whole plan with the fingerprint its card showed. */
  async decide(plan: string, hash: string, approve: boolean): Promise<void> {
    await this.#answer(() => planDecide(plan, hash, approve), plan);
  }

  /** Answer a step that asks again, with the step's own fingerprint. */
  async decideStep(plan: string, step: number, hash: string, approve: boolean): Promise<void> {
    await this.#answer(() => planStepDecide(plan, step, hash, approve), plan);
  }

  async stopPlan(plan: string): Promise<void> {
    await this.#answer(() => planStop(plan), plan);
  }

  async #answer(call: () => Promise<unknown>, plan: string): Promise<void> {
    if (this.answering) return;
    this.answering = plan;
    try {
      await call();
    } catch (error) {
      toast.err(errorText(error));
    } finally {
      this.answering = null;
      await this.refresh();
    }
  }
}

export const assistant = new AssistantStore();
