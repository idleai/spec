# Product specification

Write the `spec/product` entry in [main.yaml](examples/eventbrite/main.yaml). The [CDDL source](schema/spec.cddl) defines the document structure and generates the [Swift-style grammar](schema/spec.grammar) and [JSON Schema](schema/spec.schema.json).

## Entry

| Field | Required content |
|---|---|
| `format` | `spec/product` |
| `product` | A `name`, a `purpose` and a `roles` map describing at least one role. |
| `features` | One or more features, each with a `goal` and at least one flow defined in `flows` or referenced in `uses`. |

Feature, flow and step order matters. Flow IDs and check IDs must each be unique across the product. Step IDs must be unique within their flow.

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
```

- Give each step one key. Describe it in prose or with `intent`. A step may also call an action with `perform` or a flow with `use`, never both.
- A feature’s `uses` shares an existing flow. A step’s `use` calls it at that point. Calls cannot form cycles.
- Write conditions in plain language under `when` on a flow, step or check.
- Flows inherit their feature’s `platforms` and may narrow the list.

## Checks

Attach each check to the narrowest relevant product, feature or flow. Write a sentence or an object with `expect` and optional `when`, `basis` and `metric`. The compiler treats `metric` as an annotation.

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

### Types and actions

Define [model types](examples/eventbrite/model.yaml) with JSON Schema. Use `#/$defs/Ticket` inside a schema and `Ticket[]` for an array in an action signature.

Each action declares its owning `flow`, `kind` and `result`. Map `inputs` to types and `errors` to IDs in the action’s `checks`.

A `query` reads state. A `command` may declare `changes` to a stored `entity`. Supply a `field` to validate `from` and `to` against its type. A null origin means creation and a list gives alternative origins.

### Platform mapping

A [platform trace](examples/eventbrite/web.yaml) lists screen `visits` in order. After the first visit, each `via` names a `control` on the previous screen, records an `unresolved-hotspot` or uses `sequence-only` when only the order is known.

```yaml
implements:
  buy-ticket: {choose: 1, order: 3}
```

Map observed steps to visit numbers starting at 1. Preserve step order. Several steps can share a visit.

Screen regions nest under `viewport`. Optional bounds give left, top, right and bottom as percentages. Inspection checks can reference the viewport, a region or a control. A screen’s optional `actor` describes the observed role in free text. Mobbin capture uses this description to suggest a product role.

Bind a control to a query or command. A binding without a control describes a query on screen load. Inputs must match the types in `model.context`.
