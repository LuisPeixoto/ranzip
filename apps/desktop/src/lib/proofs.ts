// Proof of a piece of work (ADR-0109) and the review by someone who did not write it (ADR-0110), as the Review shows them. Pure: the
// node tests read it, and the screen draws what it returns. What a run found (`detail`) and what a reviewer wrote came from a page or a
// model: they are shown as one line of plain text, never as markup.
import type { ProofStatus, ProofsView, WorkCodeReview } from "./api.ts";
import { type Key } from "./i18n/index.ts";
import type { UiTone } from "./ui/tone.ts";

/** How a status looks: a tone and the words, never colour alone. */
export function statusLook(status: ProofStatus): { tone: UiTone; key: Key } {
  switch (status) {
    case "proved":
      return { tone: "ok", key: "review.proofs.status.proved" };
    case "accepted":
      return { tone: "info", key: "review.proofs.status.accepted" };
    case "failed":
      return { tone: "err", key: "review.proofs.status.failed" };
    case "stale":
      return { tone: "warn", key: "review.proofs.status.stale" };
    default:
      return { tone: "muted", key: "review.proofs.status.unproved" };
  }
}

/** How many criteria and screens hold, and how many there are. A criterion a person accepted holds. */
export function proofCounts(view: Pick<ProofsView, "criteria" | "screens">): { held: number; total: number } {
  const holds = (status: ProofStatus) => status === "proved" || status === "accepted";
  const held = view.criteria.filter((c) => holds(c.status)).length + view.screens.filter((s) => holds(s.status)).length;
  return { held, total: view.criteria.length + view.screens.length };
}

/** Whether a screen's picture is of the approved screen: the record describes each as "… as built" or "… as approved", in English. */
export const isApprovedPicture = (alt: string): boolean => alt.endsWith("as approved");

/** Whether a person can accept the criterion by name: it is not proved or accepted already. */
export const canAccept = (status: ProofStatus): boolean => status !== "proved" && status !== "accepted";

/** The reviews of the commit the work stands at now, then the older ones; each says whether it is of the current commit. */
export function reviewRows(reviews: readonly WorkCodeReview[] | undefined, tip: string | null): { review: WorkCodeReview; current: boolean }[] {
  return [...(reviews ?? [])]
    // The record leaves an empty list of findings out, so it is put back here.
    .map((review) => ({ review: { ...review, findings: review.findings ?? [] }, current: tip !== null && review.tree === tip }))
    .sort((a, b) => Number(b.current) - Number(a.current) || b.review.at - a.review.at);
}

/** Why a file is held back as test data (ADR-0114), as the Review says it. */
export const heldKeys = {
  written: "review.held.why.written",
  database: "review.held.why.database",
  password_hash: "review.held.why.password_hash",
  account: "review.held.why.account",
  session: "review.held.why.session",
} as const satisfies Record<string, Key>;
