# Product specification

Write the `spec/product` entry in [main.yaml](examples/eventbrite/main.yaml). The [CDDL source](schema/spec.cddl) defines the document structure and generates the [Swift-style grammar](schema/spec.grammar) and [JSON Schema](schema/spec.schema.json).

## Entry

| Field | Required content |
|---|---|
| `format` | `spec/product` |
| `product` | A `name`, a `purpose` and a `roles` map describing at least one role. |
| `features` | One or more features, each with a `goal` and at least one flow defined in `flows` or referenced in `uses`. |

A `plain-text` value may span several lines and must contain at least one non-whitespace character.

Feature, flow and step order matters. Flow IDs, action IDs and check IDs must each be unique across the product. Step IDs must be unique within their flow.

## Roles

Define each role once in `product.roles`. A role can represent a person, an organization or a system. Give it a short ID and describe what it does.

```yaml
roles:
  guest: Books and pays for a stay.
  host: Offers a home and responds to booking requests.
  system: Expires unanswered requests when the deadline passes.
```

Use `as` to name the role responsible for a flow. Steps use that role by default. In [Airbnb](examples/airbnb/main.yaml), a guest starts the booking and the host handles the decision.

```yaml
book-with-a-host:
  as: guest
  story: Request a stay and let the host respond.
  steps:
    - request: {use: request-stay}
    - decide: {as: host, use: decide-request}
```

The compiler checks every `as` against `product.roles`.

## Flows and steps

Each flow needs `as`, a `story` and at least one step or check. Eventbrite’s `buy-ticket` flow shows all three ways to write a step.

```yaml
buy-ticket:
  as: attendee
  story: Register and retrieve an issued ticket.
  when: Tickets are on sale for an event in the attendee app.
  steps:
    - choose: Select the ticket and enter registration details.
    - order: {perform: issueOrder, intent: Place the order and check the resulting order confirmation.}
    - retrieve: {use: retrieve-ticket}
  checks:
    buy:
      expect: The completed order's ticket can be retrieved from the attendee's Tickets area.
      basis: documented
    issueOrder-sold-out:
      expect: An exhausted date cannot issue another ticket.
      basis: proposed
  actions:
    issueOrder:
      kind: command
      allow: [attendee]
      inputs: {admission: Id, order: Id, price: Count}
      result: Order
      errors: {sold_out: issueOrder-sold-out}
      changes:
        - {entity: Order, field: status, from: null, to: issued}
```

- Give each step one key. Describe it in plain text or with `intent`. A step may also call an action with `perform` or a flow with `use`, never both.
- A feature’s `uses` shares an existing flow. A step’s `use` calls it at that point. Calls cannot form cycles.
- Write conditions in plain language under `when` on a flow, step or check.
- Flows inherit their feature’s `platforms` and may narrow the list.

## Actions

Declare each action once under its flow’s `actions`. Any flow can call it by ID with `perform`, even before its declaration. Screen bindings use the same ID. For example, in [Airbnb](examples/airbnb/main.yaml), `message-host` defines `sendMessage` and `choose-a-home` reuses it for the host’s reply.

- Set `allow` to a nonempty list of distinct IDs from `product.roles`. For each `perform`, the compiler checks the step’s `as`, falling back to the calling flow’s `as`. In Airbnb, `allow: [guest, host]` lets both parties send a message.
- Omitting `allow` leaves the action without a role restriction. The compiler checks the written steps. The application still handles permissions and record ownership at runtime.
- Each action needs a `kind` and a `result` type. Map `inputs` to types. Each `errors` value must name a check that applies to the action, including inherited checks.
- A `query` reads state. A `command` may declare `changes` to a stored `entity`. Supply a `field` to validate `from` and `to` against its type. A null origin means creation and a list gives alternative origins.

To migrate an older package, move each `model.actions` entry into the flow named by its `flow` field, then remove that field. Review every `perform` that calls the action when choosing its `allow` list.

## Checks

Declare a check once at the narrowest level where it applies. Write a sentence or an object with `expect` and optional `when`, `basis` and `metric`.

| Declare the check on | Where it applies |
|---|---|
| Product | Every feature, flow and action in the product. |
| Feature | The flows declared in that feature and their actions. |
| Flow | The flow and, by default, every action declared in it. |

In [IFTTT](examples/ifttt/main.yaml), all 15 actions inherit the product’s `authenticated` check. Each can map `sign_in_required` directly to that ID. In the Eventbrite example above, `issueOrder` inherits both checks from `buy-ticket`.

When different actions handle different outcomes, list the relevant IDs under the action’s `checks`. This list replaces the default flow checks and can reference checks declared elsewhere in the product. For example, [Airbnb](examples/airbnb/main.yaml) uses `checks: [preview]` on `previewCancellation` and `checks: [cancel, documented-cancel]` on `cancelStay`. An empty list selects no flow checks. Product and feature checks always remain in effect.

Inheritance follows the declaring feature and flow. Reusing a flow or calling an action elsewhere leaves its checks unchanged. The compiler combines inherited and selected IDs once each, in that order. It preserves `when` and `metric` for readers and tools without evaluating them.

The Rust library exposes the resolved checks in `Spec::view()` and `Spec::actions()`. `Spec::state()` retains the authored declarations.

| `basis` | Meaning |
|---|---|
| `observed` | A visible state or captured interaction. |
| `documented` | A source in `model.sources` supplies a URL and lists the check ID in `supports`. |
| `proposed` | A design decision for this product. |

## Package files

Register optional parts in the entry. Each uses either an inline `document` or a relative `file` that resolves inside the package. Only the entry declares `format`. Platform output formats are `html`, `swiftui` and `json`.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
  ios: {file: ios.yaml, view_format: swiftui}
includes:
  model: {file: model.yaml}
```

### Shared model

Define [model types](examples/eventbrite/model.yaml) with JSON Schema. Use `#/$defs/Ticket` inside a schema and `Ticket[]` for an array in an action signature.

The model also declares stored resources and relationships, services used by flows and actions, context for screen bindings and sources for documented checks.

### Platform mapping

A [platform trace](examples/eventbrite/web.yaml) lists screen `visits` in order. After the first visit, each `via` names a `control` on the previous screen, records an `unresolved-hotspot` or uses `sequence-only` when only the order is known.

```yaml
implements:
  buy-ticket: {choose: 1, order: 3}
```

Map observed steps to visit numbers starting at 1. Preserve step order. Several steps can share a visit.

Screen regions nest under `viewport`. Optional bounds give left, top, right and bottom as percentages. Inspection checks can reference the viewport, a region or a control. A screen’s optional `actor` describes the observed role in free text. Mobbin capture uses this description to suggest a product role.

Bind a control to a query or command. A binding without a control describes a query on screen load. Inputs must match the types in `model.context`.
