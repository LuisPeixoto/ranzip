import assert from "node:assert/strict";
import { test } from "node:test";

import { isNativePackage, processorOf, shortHash } from "./skills.ts";

test("only a wheel built for one system is native", () => {
  const url = (file: string) => `https://files.pythonhosted.org/p/${file}`;
  assert.equal(isNativePackage({ ecosystem: "pypi", url: url("pypdf-5.1.0-py3-none-any.whl") }), false);
  assert.equal(isNativePackage({ ecosystem: "pypi", url: url("pillow-11.0.0-cp312-cp312-manylinux_2_28_x86_64.whl") }), true);
  assert.equal(isNativePackage({ ecosystem: "npm", url: "https://registry.npmjs.org/n/-/n-1.0.0.tgz" }), false);
});

test("a hash is shown by its two ends", () => {
  assert.equal(shortHash("3f9a0000c2e1"), "3f9a…c2e1");
});

test("a native wheel says which processor it is for, so two of one version can be told apart", () => {
  const url = (file: string) => `https://files.pythonhosted.org/p/${file}`;
  assert.equal(processorOf(url("markupsafe-3.0.2-cp312-cp312-manylinux_2_17_x86_64.manylinux2014_x86_64.whl")), "x86-64");
  assert.equal(processorOf(url("markupsafe-3.0.2-cp312-cp312-manylinux_2_17_aarch64.manylinux2014_aarch64.whl")), "ARM64");
  assert.equal(processorOf(url("six-1.17.0-py2.py3-none-any.whl")), null);
});
