import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const suite = JSON.parse(await readFile(new URL("./cases.json", import.meta.url), "utf8"));
export const caseIds = suite.cases.map((example) => example.id);

// Each case starts from its own fixture and exercises product actions through an adapter.
export async function runCase(id, adapter) {
  const example = suite.cases.find((candidate) => candidate.id === id);
  assert.ok(example, `Unknown example ${id}`);
  await adapter.reset(structuredClone(suite.fixtures[example.given]));
  const saved = new Map();
  for (const step of example.steps) {
    const inputs = structuredClone(step.with ?? {});
    for (const [name, value] of Object.entries(inputs)) {
      if (value && Object.hasOwn(value, "saved") && Object.keys(value).length === 1) {
        assert.ok(saved.has(value.saved), `Missing saved result ${value.saved}`);
        inputs[name] = saved.get(value.saved);
      }
    }
    const invocation = { actor: step.as, action: step.perform, inputs };
    if (step.platform !== undefined) invocation.platform = step.platform;
    const actual = await adapter.perform(invocation);
    const label = `${id} / ${step.perform}`;
    if (Object.hasOwn(step.expect, "error")) {
      assert.deepEqual(actual, { error: step.expect.error }, label);
      continue;
    }
    assert.ok(Object.hasOwn(actual, "value") && !Object.hasOwn(actual, "error"), label);
    if (Object.hasOwn(step.expect, "value")) assert.deepEqual(actual.value, step.expect.value, label);
    for (const [field, value] of Object.entries(step.expect.fields ?? {})) {
      assert.deepEqual(actual.value[field], value, `${label} / ${field}`);
    }
    for (const [key, field] of Object.entries(step.save ?? {})) {
      assert.ok(Object.hasOwn(actual.value, field), `${label} / ${field}`);
      saved.set(key, actual.value[field]);
    }
  }
}
