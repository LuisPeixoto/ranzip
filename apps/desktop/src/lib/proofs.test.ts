import { strict as assert } from "node:assert";
import { test } from "node:test";

import type { ProofsView, WorkCodeReview } from "./api.ts";
import { canAccept, isApprovedPicture, proofCounts, reviewRows, statusLook } from "./proofs.ts";

const view = (criteria: string[], screens: string[]): Pick<ProofsView, "criteria" | "screens"> => ({
  criteria: criteria.map((status, i) => ({ criterion: `R${i + 1}.1`, status: status as never, detail: null, accepted_by: null, images: [] })),
  screens: screens.map((status, i) => ({ screen: `s${i}.html`, status: status as never, detail: null, images: [] })),
});

test("a criterion a person accepted holds, a stale or failed one does not", () => {
  assert.deepEqual(proofCounts(view(["proved", "accepted", "failed", "stale", "unproved"], ["proved", "failed"])), { held: 3, total: 7 });
  assert.deepEqual(proofCounts(view([], [])), { held: 0, total: 0 });
});

test("every status has its own tone and words, so colour is never alone", () => {
  const keys = (["proved", "accepted", "failed", "stale", "unproved"] as const).map((s) => statusLook(s).key);
  assert.equal(new Set(keys).size, 5);
  assert.equal(statusLook("failed").tone, "err");
  assert.equal(statusLook("proved").tone, "ok");
});

test("only what is not proved can be accepted by a person", () => {
  assert.equal(canAccept("proved"), false);
  assert.equal(canAccept("accepted"), false);
  for (const s of ["failed", "stale", "unproved"] as const) assert.equal(canAccept(s), true);
});

test("the reviews of the current commit come first, and each says whether it is current", () => {
  const r = (tree: string, at: number): WorkCodeReview => ({ reviewer: "reviewer", tree, approved: true, summary: "ok", findings: [], at });
  const rows = reviewRows([r("old", 5), r("tip", 1), r("old", 9)], "tip");
  assert.deepEqual(rows.map((x) => [x.review.tree, x.current]), [["tip", true], ["old", false], ["old", false]]);
  assert.equal(rows[1].review.at, 9, "newest of the older ones first");
  assert.deepEqual(reviewRows(undefined, null), []);
  assert.equal(reviewRows([r("tip", 1)], null)[0].current, false, "without a known commit nothing is current");
});

test("a screen a person accepted holds, as a criterion does", () => {
  assert.deepEqual(proofCounts(view([], ["proved", "accepted", "failed"])), { held: 2, total: 3 });
});

test("a review with no findings is read as an empty list: the record leaves the field out", () => {
  // Seen in the real app: an approval with nothing found blanked the whole Work screen.
  const kept = { reviewer: "reviewer", tree: "tip", approved: true, summary: "ok", at: 1 } as unknown as WorkCodeReview;
  assert.deepEqual(reviewRows([kept], "tip")[0].review.findings, []);
});

test("the picture of the approved screen is told apart from the built one by what the record says of it", () => {
  assert.equal(isApprovedPicture("sign.html as approved"), true);
  assert.equal(isApprovedPicture("sign.html as built"), false);
  assert.equal(isApprovedPicture(""), false);
});
