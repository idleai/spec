# Product specification

The only entry format is `spec/product`. A product has features. Each feature owns or reuses flows. Attach further detail to those three concepts.

The [CDDL source](schema/spec.cddl) defines the structure shared by YAML and typed Markdown. Start at `spec` for an entry or resolved export, or at `model`, `platform` or `examples` for a separate file. Map fields can appear in any order.

The generated [plain-text grammar](schema/spec.grammar) follows [Swift’s conventions](https://github.com/swiftlang/swift-book/blob/main/Style.md#formal-grammar). An arrow introduces a rule, `|` separates alternatives and `?` marks the preceding item as optional. Double quotes mark literals. Patterns between slashes match a whole string or decimal number. A range such as `0…100` includes both endpoints.

The [Rust compiler](src/lib.rs) validates structure with the generated [JSON Schema](schema/spec.schema.json), then resolves identities, types and cross-references. The schema also enforces calendar dates, URI syntax and distinct entries in ID arrays. The JSON Schema definitions authored in `model.types` describe the product’s own data.

## Read from the top

| Concept | Field | Meaning |
|---|---|---|
| Product | `product.name`, `purpose`, `people` | The product name, benefit and a map of role IDs to descriptions. Optional `scope` states boundaries. |
| Feature | `features.<id>.goal` | One outcome the user values. The order of features is the product's reading order. |
| Flow | `features.<id>.flows.<id>` | A story, its primary actor and the steps or checks that make the outcome concrete. |

The [Eventbrite entry](examples/eventbrite/main.yaml) groups 14 flows under three goals. Follow the [ticket case](examples/eventbrite/examples.yaml) to see how publication, purchase, retrieval and admission work together. The [examples index](examples/README.md) covers all ten products.

### Flow semantics

A flow has `actor` and `story`, with at least one step or check. Put an entry condition in `when`. Use a list of one-key mappings for steps. Each key is stable within the flow. Order matters.

```yaml
buy-ticket:
  actor: attendee
  story: Register and retrieve an issued ticket.
  when: Tickets are on sale for an event in the attendee app.
  steps:
    - choose: Select the ticket and enter registration details.
    - order:
        intent: Place the order and check the resulting order confirmation.
        perform: issueOrder
    - retrieve:
        use: retrieve-ticket
  checks:
    buy:
      expect: The completed order's ticket can be retrieved from the attendee's Tickets area.
      basis: documented
    issueOrder-sold-out:
      expect: An exhausted date cannot issue another ticket.
      basis: proposed
```

- A sentence describes an observable step. A structured step can supply `intent`, name a reusable flow with `use`, or invoke a typed action with `perform`. An action and a flow call are mutually exclusive.
- Use `actor` on a step for a handoff. Use `when` on a step or check when the condition applies only there. Conditions are natural language.
- Define each flow once. Feature-level `uses: [retrieve-ticket]` makes an existing flow available within another goal. A step's `use` composes it at a particular point. Recursive composition is invalid.
- A feature or flow can restrict its scope to named platforms with `platforms: [web]`. A child flow inherits its feature's scope unless it narrows that scope.

### Checks

Put checks on the narrowest relevant product, feature or flow. Check IDs and flow IDs are each unique across a product. Use a sentence or an object with `expect` and optional `when`, `basis` and `metric`.

| Basis | What the check establishes |
|---|---|
| `observed` | A visible state or captured interaction. A displayed receipt alone cannot prove settlement. |
| `documented` | A requirement supported by a URL and a `supports` link in `model.sources`. |
| `proposed` | A design decision in the product under specification. |

Metrics are structured annotations. An adapter implements any measurement. A case can mention several checks. A related case in a generated index might exercise only one step of a larger story.

## One package

Each registered part is either a package-relative `file` or an inline `document`. Absolute paths and paths resolving outside the package are rejected. Only the entry declares the format.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
  ios: {file: ios.yaml, view_format: swiftui}
includes:
  model: {file: model.yaml}
  examples: {file: examples.yaml}
```

| Part | Contents |
|---|---|
| [Web](examples/eventbrite/web.yaml) and [iOS](examples/eventbrite/ios.yaml) | A platform ID, local flow traces and screens. A platform can use HTML, SwiftUI or JSON output. |
| [Model](examples/eventbrite/model.yaml) | Named types, actions, resources, external services, context slots and supporting sources. |
| [Examples](examples/eventbrite/examples.yaml) | Starting fixtures and ordered executable cases. |

### Platform mapping

A local trace has ordered `visits`. The first names a screen. Every following visit names a screen and an incoming `via` transition. A `control` transition references a control on the preceding screen. `unresolved-hotspot` records an unmatched target. `sequence-only` records order alone. Repeated visits are meaningful.

A trace's `implements` maps shared flow IDs to step IDs and one-based visit numbers. Several steps can share a visit. Anchors must follow the shared step order. Omit unobserved steps. Preserve uncertainty about whether the same object appears across visits.

```yaml
implements:
  retrieve-ticket: {start: 1, finish: 2}
```

A screen contains regions, controls and inspection checks. The top-level parent is `viewport`. Optional bounds give left, top, right and bottom percentages. A binding without a control is a load query. A control binding can invoke a query or command. Its inputs come from type-compatible model context slots.

### Types and actions

Define JSON Schema types in `model.types`. A local reference such as `#/$defs/Ticket` points to a named type. Use `Ticket[]` for an array of that type. Every action names its owning `flow`, its `kind` and its `result`. Optional inputs map names to types. Error codes map to check IDs that the action lists in `checks`.

A query reads state. A command may declare `changes`. A change names a stored `entity` and its `from` and `to` values. With a `field` the checker validates literal endpoints against the property type. A null origin represents creation. A list of origins represents alternatives. Changes without a field describe intent. Storage keys and parent-child relationships refer to declared resource fields.

### Cases

Each case begins with an isolated copy of its `given` fixture. Its `covers` list names the promises under test. A case must call at least one linked action for every covered check that has linked actions.

- A step names a principal with `as`, an action with `perform`, inputs with `with` and optionally a platform.
- Use exactly one expectation. `value` matches the complete result, `fields` checks a nonempty subset, and `error` matches a declared business failure.
- Use `save: {ticket-id: id}` to keep the returned ticket ID and `with: {ticket: {saved: ticket-id}}` to scan that ticket later. A failed step cannot save a field.
- The generated harness calls `reset(fixture)` and `perform({ actor, action, inputs, platform? })`. The adapter returns `{ value }` or `{ error }`. Test the effect with a new read whenever persistence, visibility or another account matters.

## Typed Markdown

The [Markdown entry](examples/eventbrite/main.md) carries the same data as the YAML entry. The product title and format lead the file. Section headings retain their keys in backticks. A feature heading gives its goal and ID. A flow heading gives its story and ID. Bold labels name fields, nested lists represent mappings and numbered lists preserve order. Backtick-delimited JSON preserves non-string scalars, simple arrays and strings requiring escapes.

Edit either entry and use `cargo run --locked -- convert PATH --write` to update its peer. The converter validates the chosen input and checks the round trip before replacing the sibling. Formatting, YAML comments and anchor names may change. The resolved `state.yaml` embeds the platform documents, model and examples so the product can be checked and projected in isolation.
