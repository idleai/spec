# Product specification

Start with the [hands-on tutorial](tutorial/README.md) to write a spec from scratch. For a quick review, use the [drafting checklist](README.md#checklist-for-drafting-a-new-spec) or open [Eventbrite’s main.yaml](examples/eventbrite/main.yaml).

[CDDL with examples](schema/spec.cddl) · [Swift-style grammar](schema/spec.grammar) · [JSON Schema](schema/spec.schema.json)

## Format version

The first version is `idle-spec/0.1`. The required top-level `format` identifies both the version and the kind of document. Use the exact value for each file.

| Document | Header | Example |
|---|---|---|
| Product or self-contained export | `format: idle-spec/0.1/product` | [Coffee Card](tutorial/coffee-card/main.yaml) |
| Workspace manifest | `format: idle-spec/0.1/workspace` | [Five open-source products](examples/open-source.yaml) |
| Shared module | `format: idle-spec/0.1/module` | [Kubernetes label selectors](workspaces/kubernetes/modules/labels.yaml) |

To migrate an unversioned package, replace the top-level `format` in each product, workspace and module. Keep separate model and platform files as they are. They inherit the product’s format. Leave JSON Schema fields such as `format: date` and the product’s optional `revision` unchanged.

The compiler accepts only the exact identifiers above. Run `spec check` on the workspace manifest to validate each product with its modules, or pass a standalone product’s `main.yaml`.

## Entry

| In `main.yaml` | What to write |
|---|---|
| `format` | `idle-spec/0.1/product` |
| `product` | A `name`, a `purpose` and at least one role in `roles`. |
| `features` | At least one feature. Each needs a `goal` and at least one flow, declared in `flows` or shared through `uses`. |
| `contracts` | Optional [shared action contracts](#shared-action-contracts) for signatures and rules. |
| `model` | Optional [types, storage, services, context, sources and notes](#shared-model), inline or in a file. |
| `platforms` | Optional [screen and navigation mappings](#platform-mapping) for each platform. |

Use one YAML document per file and unique string keys. A flow ID must be unique across the product. The same rule applies separately to action IDs and check IDs. Step IDs only need to be unique within their flow.

### Human notes and locks

Only a product, feature, flow, shared contract or screen can carry these two optional fields. Omit both by default.

- `note` holds human-written text. The [reconciler](crates/reconciler/README.md#reviewing-a-result) preserves it and keeps it out of inference. The rest of the declaration can still change.
- `lock: true` freezes the declaration and everything nested inside it during reconciliation. A locked feature keeps its goal, flows, steps, actions and checks. It cannot gain or lose children. A screen lock covers its regions, controls, checks and bindings. Set `product.lock` to freeze the whole package.

Locks follow ownership. A reference through `uses`, `use`, `perform`, `extends` or `with` leaves the referenced declaration independently editable. To unlock, remove the flag or set it to `false` where you set it. A child cannot override an ancestor’s lock.

## Roles

Define each role once in `product.roles`. A role can represent a person, team or system. Steps inherit the flow’s `as` unless they specify their own role.

## Flows and steps

A flow needs `as`, a `story` and at least one step or check. This excerpt from [Eventbrite’s `buy-ticket`](examples/eventbrite/main.yaml#L69-L87) shows a sentence, an action call and a flow call.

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

Give each step one ID. A structured step can describe an `intent` on its own or call an action with `perform` or a flow with `use`. Both calls accept optional `intent`, `inputs` and `expect`. Use `when` to describe a condition in words. The compiler does not evaluate it.

Use `uses` on a feature to list flows declared elsewhere. Membership leaves each flow’s original checks and roles in place. A step with `use` calls the flow and can consume its exported result. Flow calls cannot form cycles.

## Actions

Declare an action once under a flow’s `actions`. Other flows can call it by ID. Every action needs a `kind` and a `result`, declared locally or inherited through `extends`.

| Field | Eventbrite’s `scanTicket` | Meaning |
|---|---|---|
| `kind` | `command` | A command can change data. A query reads it. |
| `result` | `Ticket` | The type returned. |
| `inputs` | `{ticket: Id}` | Each input and its type. |
| `allow` | `[staff]` | Roles allowed to perform the action. |
| `errors` | `{already_used: scanTicket-already-used}` | Each error maps to a check that applies to the action. |
| `changes` | `Ticket.used` goes from `false` to `true`. | What the command changes. Use `from: null` for creation. |

The compiler checks each `perform` step against `allow` when present. The application enforces permissions at runtime. A flow or action can name a `service` declared in `model.services`.

### Shared action contracts

Declare a named `contract` in the optional top-level `contracts` map. Choose `extends` for one parent signature and `with` for one or more independent groups of inputs, checks and errors. Both work on an action or another contract. [The Redis example](tools/reuse/redis/main.yaml) gives three queries the same type guard. Only the two measurements return zero for an absent key.

```text
contracts:
  arrayRead:
    kind: query
    allow: [client]
    inputs: {key: Key}
  arrayMeasure:
    extends: arrayRead
    result: Count
    checks:
      absent-count: Return zero when the key is absent.
  indexed:
    inputs: {index: Index}

# Inside a flow
actions:
  ARCOUNT: {extends: arrayMeasure}
  ARGET: {extends: arrayRead, with: [indexed], result: Value}
```

The compiler resolves the parent, then the parts in order, then local fields. A contract can be partial. Every concrete action must end up with a kind and result. Inputs and errors merge by name. Repeated assignments must agree, including role lists. A part named in `with` cannot supply a kind, result, service or permission list, even indirectly. Cycles, unresolved references and conflicting values fail compilation. For an exception, inherit only the fields that still apply. Keep ordered changes on concrete commands.

Each contract check is declared once with a product-wide ID. It applies to every consuming action, even when the action uses `checks: []` to drop flow defaults. Multiple paths to the same check add it once. Existing product and feature rules still apply. A contract check belongs to the action and can be selected by a step that performs it. The source export keeps the references. The action index and flow view expose the resolved fields.

## Checks

Declare a rule as a sentence or a mapping with an `expect` sentence and optional `when`, `basis`, `metric` and `links`. The compiler records conditions and metrics without evaluating them. On a [call](#2-select-an-outcome-per-call), `expect` selects an outcome for that one step.

| Declare a check on | Where it applies |
|---|---|
| Product | Every feature, flow and action. |
| Feature | Flows declared in that feature and their actions. |
| Flow | The flow and, by default, all its actions. |
| Contract | Each action that selects it through `extends` or `with`, including indirectly. |

An action’s `checks` list replaces the default flow checks. It can select IDs from anywhere in the product. With `checks: []`, the action drops the flow defaults and keeps product, feature and inherited contract checks. Calling the action elsewhere leaves its checks unchanged.

Set `basis` to `observed` for something you saw, `proposed` for a design choice or `documented` for a published rule. A documented check needs a source in `model.sources` with a `title`, a `url` and the check ID in `supports`. Omit the source’s own `basis` or set it to `documented`.

### Direct source links

Use `links` on the product, a feature, a flow, a structured step or check, an action or a change. A platform, trace, screen, region, control, inspection or binding can also carry links. Each entry in the nonempty list has one URL under `code` or `test`. For example, `links: [{code: 'https://github.com/redis/redis/blob/3265c9f52ca35a0a8c8198073be947fb81a01b2a/src/t_string.c#L456-L468'}]` points directly at the Redis string lookup.

Use a commit hash and an inclusive line range for repeatable measurements. The compiler checks URL shape. The [reconciler](crates/reconciler/README.md) checks measured ranges against pinned Git objects. A direct link leaves the source requirement for a documented check unchanged.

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

An action or flow declares `inputs` as names and types. A `perform` or `use` step can supply any subset of those names, including inputs an action inherits from contracts. For each argument you supply, choose one form.

| Binding | Value passed to the call |
|---|---|
| `{input: ticket}` | The current flow’s `ticket` parameter. |
| `{step: admit, path: /id}` | The `id` field from an earlier call in the same flow. |
| `{value: 0}` | A literal checked against the destination schema. Scalars, arrays, objects and null are allowed when the schema accepts them. |

The optional `path` on `input` or `step` is a JSON Pointer. For instance, `/items/0/id` selects the first item’s ID. Escape a slash as `~1` and a tilde as `~0`. Omit the path to pass the whole value. A `value` binding takes no path.

Omitting an argument leaves it unspecified. An explicit `{value: null}` passes null and requires a nullable type. The [runner’s `reuse-workspace` flow](examples/github-actions-runner/main.yaml#L978-L990) uses null to represent a missing cleanup setting. Its [`Clean` type](examples/github-actions-runner/model.yaml#L48-L50) accepts strings and null.

Use `returns` to export the result of one unconditional call by local step ID. Without `returns`, the flow exports no value. The compiler infers the type through nested `use` calls, even across forward declarations. It puts the inferred `result` in the indexed view and preserves the source in portable exports. A call guarded with `when` can feed another step with the identical guard. A call expecting an error or `success: false` supplies no result.

Named values match by name. For inline fields, the compiler recognizes equal schemas and simple primitive widening, including integer to number. Prefer a shared `$ref` for constrained types. Paths follow local references, declared properties including `allOf`, and homogeneous arrays. The compiler checks the selected type. Optional field presence, index bounds, union narrowing and arbitrary JSON Schema implication remain outside this check.

### 2. Select an outcome per call

| Form | Meaning |
|---|---|
| `expect: {result: []}` | An exact example result. The compiler validates the literal against the exported type, including objects, arrays and explicit null. |
| `expect: {success: true}` | The invocation succeeds. Use `false` for unspecified failure. A successful query can return the Boolean value `false`. |
| `expect: {error: already_used}` | Select one declared error code of the called action. A child flow has no implicit error interface. |
| `expect: {check: isolated}` | Select one effective check of this action or flow, including inherited checks. |

Choose at most one outcome. Selecting a check leaves the other rules in force. A caller using `use` can select only checks the child flow declares or inherits.

In Docker Compose’s [`validate-wait-timeout` flow](examples/docker-compose/main.yaml#L670-L682), the same query handles both sides of a boundary.

```yaml
as: operator
story: Find the lower bound for the up command's wait timeout.
when: All other options have their default values.
steps:
  - negative:
      perform: validateUp
      inputs: {wait-timeout: {value: -1}}
      expect: {error: negative_wait_timeout}
  - zero:
      perform: validateUp
      inputs: {wait-timeout: {value: 0}}
      expect: {success: true}
```

The [`upCompatibility` contract](examples/docker-compose/main.yaml#L36-L42) gives `wait-timeout` the type `Integer` so both calls are valid. [`validateUp`](examples/docker-compose/main.yaml#L660-L668) maps `negative_wait_timeout` to the `up-timeout` check. The compiler checks the arguments and error name.

The [Compose probe](tools/probes/wait_timeout.go) runs the validator with the default options and again with [conflicting flags](examples/docker-compose/main.yaml#L684-L706). With those flags, zero passes the timeout check and the call fails with `attached_wait`.

### 3. Identify records and describe changes

Declare `changes` on a command. Each change names an `entity` in `model.storage.resources`. For a single key declared in `storage.keys` or the default `storage.key`, use `target: {input: ticket}`. For a compound key, supply each part exactly once, for example `target: {keys: {shop: {input: store}, sku: {input: item, path: /sku}}}`. Omit the target for an unspecified record.

Retain `from` and `to` for a literal transition. Alternatively name a `field` and one operation. `set` assigns a compatible value, `increment` and `decrement` take a numeric delta, and `add` and `remove` take one compatible array element. Operands and keys reference this command’s inputs and may select a path. For example, `{entity: Item, field: count, increment: {input: order, path: /quantity}}` describes a repeatable rule. Use `when` and checks to qualify the rule. No records, executions, clocks or arithmetic results are stored by the compiler.

## Workspaces and modules

A [workspace](workspaces/kubernetes/workspace.yaml) groups products that live in the same repository. Use it when multiple products share behavior or a model, or when a single product needs to split features across files. Standalone products can continue to use just `main.yaml`.

| Declaration | Meaning |
|---|---|
| `format: idle-spec/0.1/workspace` | A manifest, conventionally `workspace.yaml` |
| `modules.<id>.file` | A relative path to a reusable [module](workspaces/kubernetes/modules/labels.yaml) |
| `products.<id>.file` | A relative path to a [product entry](workspaces/kubernetes/kubectl/main.yaml) |
| `products.<id>.modules` | An optional ordered list of distinct module IDs used by this product |
| `format: idle-spec/0.1/module` | A file containing one or more of `features`, `contracts` and inline `model` |

A module can serve many products. The product supplies its roles, product checks, local features and platforms. Its own model and platform files stay relative to its directory. Workspace references stay inside the manifest directory, including after resolving symbolic links.

The compiler adds the selected declarations to each product before checking references. A flow can call a shared flow with `use`, a shared action with `perform` or a contract through `extends` and `with`. Each product sees only its selected modules. Modules form a flat list. There are no implicit imports, nested products or calls across product boundaries.

IDs stay local to the resulting product. Two products may each declare a check named `parse-failure`. Two modules selected by the same product must have distinct names within each declaration group, including type names and top-level note keys. Shared storage resources, per-resource keys and relationships are combined. Conflicting global keys or partitions fail validation. Give each declaration one owner and use a dotted ID such as `labels.parse` if needed.

Use `spec check workspaces/kubernetes --product kubectl` to check one member in context. Checking its file directly treats it as a standalone product. In Rust, `Workspace::load` resolves the manifest, `members()` lists the products and `product(id)` compiles one. Each resulting `Spec::state()` is an independent `idle-spec/0.1/product` document. The [schema](schema/spec.schema.json) exposes the workspace and module rules at `#/$defs/workspace` and `#/$defs/module`.

## Package files

For a non-visual product, omit `platforms`. In [pandas](examples/pandas/main.yaml), returning a new table is a query and editing the owning frame is a command. In [Redis](examples/redis/main.yaml), reading a new entry through a consumer group is a command because it changes pending delivery state.

Declare the optional `model` and `platforms` at the top level of `main.yaml`. File paths are relative to the package and must stay inside it.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
  ios: {file: ios.yaml, view_format: swiftui}
model: {file: model.yaml}
```

### Shared model

All features and platforms share one model. Put its fields directly under `model` as in the [inline Redis example](tools/reuse/redis/main.yaml), or use `model: {file: model.yaml}` as in [Eventbrite](examples/eventbrite/main.yaml). The separate file starts with the fields themselves. A file reference cannot be mixed with inline fields. Portable exports always embed the model directly.

Define [types](examples/eventbrite/model.yaml) with JSON Schema. Use `#/$defs/Ticket` inside a schema and `Ticket[]` for an array in an action. The model also holds `storage`, `services`, `context`, `sources` and `notes`.

To migrate an earlier package, move `includes.model.file` to `model.file` or move the contents of `includes.model.document` directly under `model`. Remove the old `includes` key. Existing `model.yaml` files need no changes.

### Platform mapping

Each platform accepts a relative `file` or an inline `document`. The supported view formats are `html`, `swiftui` and `json`.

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

Use `bindings` to connect a control to an action or run a query on screen load. A screen binding must map every action input to a slot of the same type in `model.context`. For example, [Eventbrite on iOS](examples/eventbrite/ios.yaml#L72) names a slot directly with `inputs: {order: retrieveTicketOrder}`. The three [argument forms](#1-bind-inputs-and-export-a-result) apply to `perform` and `use` steps.
