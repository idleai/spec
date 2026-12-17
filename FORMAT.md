# Product specification

Start with the [drafting checklist](README.md#checklist-for-drafting-a-new-spec) or open [Eventbrite’s main.yaml](examples/eventbrite/main.yaml).

[CDDL with examples](schema/spec.cddl) · [Swift-style grammar](schema/spec.grammar) · [JSON Schema](schema/spec.schema.json)

## Entry

| In `main.yaml` | What to write |
|---|---|
| `format` | `spec/product` |
| `product` | A `name`, a `purpose` and at least one role in `roles`. |
| `features` | At least one feature. Each needs a `goal` and at least one flow, declared in `flows` or shared through `uses`. |

Keep flow, action and check IDs unique across the product. Step IDs only need to be unique within their flow.

## Roles

Define each role once in `product.roles`. A role can represent a person, team or system. Steps inherit the flow’s `as` unless they specify their own role.

## Flows and steps

A flow needs `as`, a `story` and at least one step or check. This excerpt from `buy-ticket` in [main.yaml](examples/eventbrite/main.yaml) shows all three ways to write a step.

```yaml
as: attendee
story: Register and retrieve an issued ticket.
inputs: {admission: Id, order: Id, price: Count}
returns: retrieve
when: Tickets are on sale for an event in the attendee app.
steps:
  - choose: Select the ticket and enter registration details.
  - order:
      intent: Place the order and check the resulting order confirmation.
      perform: issueOrder
      inputs:
        admission: {input: admission}
        order: {input: order}
        price: {input: price}
      expect: {check: buy}
  - retrieve:
      use: retrieve-ticket
      inputs: {order: {step: order, path: /id}}
```

Give each step one ID. Write a sentence, call an action with `perform` or call another flow with `use`. Add `when` for a condition or `intent` to explain a call. Flow calls cannot form cycles.

## Actions

Declare an action once under a flow’s `actions`. Any flow can call it by ID. Every action needs a `kind` and a `result`.

| Field | Eventbrite’s `scanTicket` | Meaning |
|---|---|---|
| `kind` | `command` | A command can change data. A query reads it. |
| `result` | `Ticket` | The type returned. |
| `inputs` | `{ticket: Id}` | Each input and its type. |
| `allow` | `[staff]` | Roles allowed to perform the action. |
| `errors` | `{already_used: scanTicket-already-used}` | Each error maps to a check that applies to the action. |
| `changes` | `Ticket.used` goes from `false` to `true`. | What the command changes. Use `from: null` for creation. |

The compiler checks each `perform` step against `allow` when present. The application enforces permissions at runtime.

## Checks

Write the expected outcome as a sentence or use `expect` with optional `when`, `basis` and `metric`. The compiler records conditions and metrics without evaluating them.

| Declare a check on | Where it applies |
|---|---|
| Product | Every feature, flow and action. |
| Feature | Its own flows and their actions. |
| Flow | The flow and, by default, all its actions. |

An action’s `checks` list replaces the default flow checks. It can select IDs from anywhere in the product. Use `checks: []` to keep only product and feature checks. Calling the action elsewhere leaves its checks unchanged.

Set `basis` to `observed` for something you saw, `proposed` for a design choice or `documented` for a published rule. A documented check needs a source in `model.sources` with a `url` and the check ID in `supports`.

## Typed calls

Add these fields only where the connection matters. [Eventbrite](examples/eventbrite/main.yaml) uses one ticket on both scans. Its flow accepts `inputs: {ticket: Id}` and exports the first scan with `returns: admit`. The second scan uses the ID of the admitted ticket.

```text
- admit:
    perform: scanTicket
    inputs: {ticket: {input: ticket}}
    expect: {success: true}
- scan:
    perform: scanTicket
    when: Someone presents the same ticket a second time.
    inputs: {ticket: {step: admit, path: /id}}
    expect: {error: already_used}
```

### 1. Bind inputs and export a result

Both `perform` and `use` can supply any subset of their callee’s named inputs. Omitted arguments stay unspecified. A reference starts at a typed input of this flow (`input`) or an earlier call in this flow (`step`). An optional `path` is a JSON Pointer. For instance, `/items/0/id` selects the first item’s ID. Escape a slash as `~1` and a tilde as `~0`. Omit the path to pass the entire value, including a large table or array.

A flow exports one unconditional call by local step ID. A caller sees only this result. The compiler infers its type through nested `use` calls, even across forward declarations. It puts the inferred `result` in the indexed view and preserves the source in portable exports. A call guarded with `when` can feed another step with the identical guard. A call expecting an error or unsuccessful completion supplies no result.

Named values match by name. For inline fields, the compiler recognizes equal schemas and simple primitive widening, including integer to number. Prefer a shared `$ref` for constrained types. Paths follow local references, declared properties including `allOf`, and homogeneous arrays. The compiler checks the selected type. Optional field presence, index bounds, union narrowing and arbitrary JSON Schema implication remain outside this check.

### 2. Select an outcome per call

| Form | Meaning |
|---|---|
| `expect: {result: []}` | An exact example result. The compiler validates the literal against the exported type, including objects, arrays and explicit null. |
| `expect: {success: true}` | The invocation succeeds. Use `false` for unspecified failure. A successful query can return the Boolean value `false`. |
| `expect: {error: already_used}` | Select one declared error code of the called action. A child flow has no implicit error interface. |
| `expect: {check: isolated}` | Select one effective check of this action or flow, including inherited checks. |

Choose at most one. Every other inherited rule still applies. A check on a child action stays local unless the flow itself declares or inherits it.

### 3. Identify records and describe changes

Only commands can describe changes. For a single key declared in `storage.keys` or the default `storage.key`, use `target: {input: ticket}`. For a compound key, supply each part exactly once, for example `target: {keys: {shop: {input: store}, sku: {input: item, path: /sku}}}`. Omit the target for an unspecified record.

Retain `from` and `to` for a literal transition. Alternatively name a `field` and one operation. `set` assigns a compatible value, `increment` and `decrement` take a numeric delta, and `add` and `remove` take one compatible array element. Operands and keys reference this command’s inputs and may select a path. For example, `{entity: Item, field: count, increment: {input: order, path: /quantity}}` describes a repeatable rule. Use `when` and checks to qualify the rule. No records, executions, clocks or arithmetic results are stored by the compiler.

## Package files

For a non-visual product, omit `platforms`. In [pandas](examples/pandas/main.yaml), returning a new table is a query and editing the owning frame is a command. In [Redis](examples/redis/main.yaml), reading a new entry through a consumer group is a command because it changes pending delivery state.

Register optional parts at the top level of `main.yaml`. Use a relative `file` inside the package or an inline `document`. The supported view formats are `html`, `swiftui` and `json`.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
  ios: {file: ios.yaml, view_format: swiftui}
includes:
  model: {file: model.yaml}
```

### Shared model

Define [types](examples/eventbrite/model.yaml) with JSON Schema. Use `#/$defs/Ticket` inside a schema and `Ticket[]` for an array in an action. The model also holds `storage`, `services`, `context` and `sources`.

### Platform mapping

List screen `visits` in order. After the first visit, `via` names a control on the previous screen or records `unresolved-hotspot` or `sequence-only`.

Map steps to visit numbers starting at 1. This is the `buy-ticket` entry under `flows` in [Eventbrite’s web.yaml](examples/eventbrite/web.yaml).

```yaml
title: Purchasing a ticket
visits:
  - screen: ticket-selection
  - screen: checkout
    via: {kind: sequence-only}
  - screen: order-confirmation
    via: {kind: sequence-only}
implements:
  buy-ticket: {choose: 1, order: 3}
```

Use `bindings` to connect a control to an action or run a query on screen load. Each input must match the type of its slot in `model.context`.
