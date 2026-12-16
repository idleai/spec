# spec

`spec` is a format for **spec-driven development**. Our goal is to build a library of static product blueprints that humans and AI agents can read, refine and use as a shared source of truth for what to build.

Each blueprint should capture as much product behavior as possible in files you can review without running the application. `main.yaml` describes who the product is for, what they can do and what each flow should achieve. An optional `model.yaml` defines the data types, actions and state changes behind those flows.

The CLI validates blueprints. The [Rust library](src/lib.rs) also supports dependency analysis and self-contained exports.

In this Eventbrite flow, an attendee opens an order to retrieve a ticket. The admission code must match the selected event and ticket type.

```yaml
format: spec/product
product:
  name: Eventbrite
  purpose: Help attendees find the right ticket at the door.
  people:
    attendee: A person with an upcoming event ticket.
features:
  get-and-manage-tickets:
    goal: Give attendees access to their tickets.
    flows:
      retrieve-ticket:
        actor: attendee
        story: Find an upcoming order and open the admission code for its ticket.
        steps:
          - start: Open the upcoming tickets list.
          - finish: Read the ticket with its admission code.
        checks:
          matching-ticket: The code belongs to the selected event and ticket type.
```

## Check a specification

`spec check <path>` takes one YAML entry or directory. For a directory it looks for `main.yaml` files recursively. Each valid package gets a summary of its features, flows, actions and cases.

Use stable Rust 1.89 or later and a native linker. From the repository root, check [Eventbrite](examples/eventbrite/main.yaml) or [all ten products](examples/README.md).

```sh
cargo run --locked -- check examples/eventbrite/main.yaml
cargo run --locked -- check examples
```

Eventbrite has [six acceptance cases](examples/eventbrite/examples.yaml). The first specifies that one scan admits the ticket holder and a second scan of the same ticket returns `already_used`.

## Author a product

Imagine a café that gives customers one stamp per paid order. Sometimes the register retries a request after a timeout. How do you make sure the same order never earns two stamps?

**Describe the rule.** Create a `coffee/` directory at the repository root and save this as `coffee/main.yaml`. Start with one customer's card.

```yaml
format: spec/product
product:
  name: Coffee Card
  purpose: Help regulars earn a free coffee.
  people:
    barista: A staff member scanning paid orders.
features:
  loyalty:
    goal: Give the customer one stamp per paid order.
    flows:
      earn-stamp:
        actor: barista
        story: Scan a receipt and show the customer their stamp count.
        steps:
          - scan: Read the order ID from the receipt.
          - stamp: {perform: stampOrder}
        checks:
          one-per-order: Scanning the same receipt again leaves the count unchanged.
```

**Define the expected results.** Append this block to the same file, with `includes` aligned with `features`. The model defines the input and result of `stampOrder`. The case starts with an empty card. Scanning receipts A, A and B should give stamp counts of 1, 1 and 2.

```yaml
includes:
  model:
    document:
      types:
        OrderId: {type: string}
        StampCount: {type: integer, minimum: 0}
      actions:
        stampOrder:
          kind: command
          flow: earn-stamp
          inputs: {order: OrderId}
          result: StampCount
          checks: [one-per-order]
  examples:
    document:
      fixtures:
        empty-card: {principals: [barista], records: []}
      cases:
        - id: retry-order
          given: empty-card
          covers: [one-per-order]
          steps:
            - {as: barista, perform: stampOrder, with: {order: A}, expect: {value: 1}}
            - {as: barista, perform: stampOrder, with: {order: A}, expect: {value: 1}}
            - {as: barista, perform: stampOrder, with: {order: B}, expect: {value: 2}}
```

**Validate the blueprint.** Check the package from the repository root.

```sh
cargo run --locked -- check coffee
```

The summary should report one feature, one flow, one action and one case. See the [format guide](FORMAT.md) for separate model files, platform mappings and more cases.

## Capture from Mobbin

The separate [spec-mobbin crate](crates/mobbin/README.md) turns authorized Mobbin releases into editable product packages.

## Change the grammar

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

`cargo test --locked` compares the checked-in copies with the build outputs. If they differ, copy `spec.grammar` and `spec.schema.json` from the directory shown in the test failure into `schema/`.

## Library choices

| Library | Decision | Reason |
|---|---|---|
| [cddl-cat](https://docs.rs/cddl-cat/latest/cddl_cat/ast/) | Build time | Parses the CDDL once for both the [JSON Schema](codegen/schema.rs) and [Swift-style grammar](codegen/swift.rs) generators. |
| [jsonschema](https://docs.rs/jsonschema/latest/jsonschema/) | Compiler | Validates documents against the generated Draft 2020-12 schema and values against product-defined schemas. Format checks are enabled. External file and network resolution are disabled. |
| [petgraph](https://docs.rs/petgraph/latest/petgraph/algo/fn.toposort.html) | Compiler | The [flow graph](src/graph.rs) uses topological sorting to detect cycles and order case propagation, and depth-first search to find callers and dependencies. |
| [Salsa](https://docs.rs/salsa/latest/salsa/) | Revisit for an editor or watch mode | Incremental queries can reuse results across edits. A single CLI run offers little reuse. |
| [Oxigraph](https://docs.rs/oxigraph/latest/oxigraph/) | Revisit for a shared RDF catalog | SPARQL could join products and external vocabularies once packages have stable identities and an RDF mapping. |
| [Rudof](https://rudof-project.github.io/rudof/) | Revisit for RDF export | SHACL and ShEx could validate exported graphs. JSON Schema already covers the product document. |

## Tests

`cargo test --locked` runs the [compiler tests](tests/compiler.rs) against the [examples](examples/README.md). Use `--workspace` to include Mobbin capture.

```sh
cargo test --locked --workspace
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
```
