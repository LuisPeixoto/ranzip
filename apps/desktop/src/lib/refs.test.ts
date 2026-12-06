import assert from "node:assert/strict";
import { test } from "node:test";

import { Refs } from "./refs.ts";

const log = () => {
  const events: string[] = [];
  return { events, refs: new Refs(() => events.push("first"), () => events.push("last")) };
};
const later = () => {
  let done!: () => void;
  const promise = new Promise<void>((resolve) => (done = resolve));
  return { promise, done };
};
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

test("the first place to be taken starts the work, and the last one to be given back stops it", async () => {
  const { events, refs } = log();
  const one = refs.take(Promise.resolve());
  const two = refs.take(Promise.resolve());
  await settle();
  assert.deepEqual(events, ["first"]);
  assert.equal(refs.count, 2);
  one();
  assert.deepEqual(events, ["first"]);
  two();
  assert.deepEqual(events, ["first", "last"]);
  assert.equal(refs.count, 0);
});

test("a place given back before it was ready is never counted, so it cannot be left behind", async () => {
  const { events, refs } = log();
  const gate = later();
  const release = refs.take(gate.promise);
  release();
  gate.done();
  await settle();
  assert.equal(refs.count, 0);
  assert.deepEqual(events, []);
});

test("giving a place back twice gives it back once", async () => {
  const { events, refs } = log();
  const one = refs.take(Promise.resolve());
  const two = refs.take(Promise.resolve());
  await settle();
  one();
  one();
  assert.equal(refs.count, 1);
  two();
  assert.equal(refs.count, 0);
  assert.deepEqual(events, ["first", "last"]);
});

test("taking and giving back at the rate of a held key leaves nothing counted", async () => {
  const { events, refs } = log();
  for (let i = 0; i < 50; i++) {
    const release = refs.take(Promise.resolve());
    if (i % 2 === 0) release();
    else {
      await settle();
      release();
    }
  }
  await settle();
  assert.equal(refs.count, 0);
  assert.equal(events.filter((e) => e === "first").length, events.filter((e) => e === "last").length);
});

test("a place whose preparation failed is not counted, and the others carry on", async () => {
  const { refs } = log();
  const broken = refs.take(Promise.reject(new Error("no")));
  const fine = refs.take(Promise.resolve());
  await settle();
  assert.equal(refs.count, 1);
  broken();
  assert.equal(refs.count, 1);
  fine();
  assert.equal(refs.count, 0);
});
