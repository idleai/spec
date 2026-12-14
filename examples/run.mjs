// Each adapter runs against the cases and harness in the projected starter.
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

export async function run(adapter) {
  const starter = process.argv[2];
  assert.ok(starter, "Supply a projected starter directory");
  const harness = resolve(starter, "acceptance/run-case.mjs");
  const { caseIds, runCase } = await import(pathToFileURL(harness));
  for (const id of caseIds) {
    await runCase(id, adapter);
    console.log("PASS", id);
  }
}

// Most examples use records keyed by type and ID, with a fresh store for each case.
class Store {
  constructor(records) {
    this.tables = new Map();
    this.seen = new Set();
    for (const { type, value } of records) this.put(type, value);
  }

  put(type, value, id = value.id) {
    assert.ok(id);
    if (!this.tables.has(type)) this.tables.set(type, new Map());
    this.tables.get(type).set(id, value);
    return value;
  }

  get(type, id, required = true) {
    const value = this.tables.get(type)?.get(id);
    if (required) assert.ok(value, `Missing ${type} ${id}`);
    return value;
  }

  edit(type, id, fields) {
    return Object.assign(this.get(type, id), fields);
  }

  values(type) {
    return Array.from(this.tables.get(type)?.values() ?? []);
  }

  first(...keys) {
    const token = JSON.stringify(keys);
    if (this.seen.has(token)) return false;
    this.seen.add(token);
    return true;
  }

  error(code) {
    return { error: code };
  }
}

export function runActions(actions) {
  return run({
    reset(fixture) {
      this.store = new Store(fixture.records);
    },
    perform({ actor, action, inputs }) {
      assert.ok(Object.hasOwn(actions, action), `Missing action ${action}`);
      const result = actions[action](this.store, inputs, actor);
      return result?.error ? result : { value: structuredClone(result) };
    },
  });
}
