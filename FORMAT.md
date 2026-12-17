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
when: Tickets are on sale for an event in the attendee app.
steps:
  - choose: Select the ticket and enter registration details.
  - order:
      intent: Place the order and check the resulting order confirmation.
      perform: issueOrder
  - retrieve: {use: retrieve-ticket}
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

## Package files

For a non-visual product, omit `platforms`. In [pandas](examples/pandas/main.yaml), returning a new table is a query and editing the owning frame is a command. In [Redis](examples/redis/main.yaml), reading a new entry through a consumer group is a command because it changes pending delivery state.

Use `use` to compose flows and `perform` to call actions. An action signature describes its inputs and result. Steps can explain where an argument comes from in `intent`. The compiler does not pass a previous result to the next step or check that the two types agree. See the [worked comparisons](examples/ANALYSIS.md#what-the-compiler-catches).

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
