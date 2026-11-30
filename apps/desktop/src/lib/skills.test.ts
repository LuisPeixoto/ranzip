import assert from "node:assert/strict";
import { test } from "node:test";

import { isNativePackage, shortHash } from "./skills.ts";

test("only a wheel built for one system is native", () => {
  const url = (file: string) => `https://files.pythonhosted.org/p/${file}`;
  assert.equal(isNativePackage({ ecosystem: "pypi", url: url("pypdf-5.1.0-py3-none-any.whl") }), false);
  assert.equal(isNativePackage({ ecosystem: "pypi", url: url("pillow-11.0.0-cp312-cp312-manylinux_2_28_x86_64.whl") }), true);
  assert.equal(isNativePackage({ ecosystem: "npm", url: "https://registry.npmjs.org/n/-/n-1.0.0.tgz" }), false);
});

test("a hash is shown by its two ends", () => {
  assert.equal(shortHash("3f9a0000c2e1"), "3f9a…c2e1");
});
