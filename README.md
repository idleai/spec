# spec

`spec` is a format for **spec-driven development**. Our goal is to build a library of static product blueprints that humans and AI agents can read, refine and use as a shared source of truth for what to build.

Each blueprint should capture as much product behavior as possible in files you can review without running the application. `main.yaml` describes who the product is for, what they can do and what each flow should achieve. An optional `model.yaml` defines the data types, actions and state changes behind those flows.

The current tools validate blueprints, trace dependencies and export self-contained specifications. We plan to explore automated refinement in a separate meta-harness that lets agents repeatedly find gaps, add detail and validate each revision.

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

## Validate the examples and export Eventbrite

Use stable Rust 1.89 or later and a native linker. Run the commands from the repository root with a fresh output path for `--out`. Once Cargo has fetched the locked dependencies, you can work offline.

```sh
cargo run --locked -- check --pairs
cargo run --locked -- project examples/eventbrite/main.yaml --out build/eventbrite
cargo run --locked -- check build/eventbrite/state.yaml
```

`check --pairs` validates [all ten product packages](examples/README.md) and verifies that each Markdown entry agrees with its YAML counterpart. `project` combines the [Eventbrite spec](examples/eventbrite/main.yaml) and its referenced files into standalone `state.yaml` and `state.json` documents. The last command validates the exported YAML on its own.

Open `build/eventbrite/acceptance/cases.json` to inspect the six scenarios. The [first case](examples/eventbrite/examples.yaml) specifies that the first scan admits the ticket holder and a second scan of the same ticket returns `already_used`.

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

**Validate the blueprint.** From the repository root, generate `coffee/main.md`, check that both versions agree and inspect the references to `earn-stamp`.

```sh
cargo run --locked -- convert coffee/main.yaml --write
cargo run --locked -- check coffee --pairs
cargo run --locked -- impact coffee/main.yaml earn-stamp
```

The impact report should list the `loyalty` feature and the `retry-order` case. If you change how stamps accrue, this tells you which scenario to review.

You can edit either `main.yaml` or `main.md`. Run `convert` on the file you edited with `--write` to replace its sibling. See the [format guide](FORMAT.md) for separate model files, platform mappings and more cases.

## Query the specification

The [Rust library](src/lib.rs) and CLI share the same resolver. The graph has one node per shared flow. Changing `retrieve-ticket` affects both `buy-ticket` and its caller `run-admission`. The impact report lists their two features, related cases and mapped platforms. The optional `rules` feature adds a Datalog review of missing evidence.

```sh
cargo run --locked -- impact examples/eventbrite/main.yaml retrieve-ticket
cargo run --locked --features rules -- review examples/duolingo/main.yaml examples/eventbrite/main.md
```

For just the compiler and graph, build with `cargo build --locked --no-default-features`.

## Work from evidence

The [authoring prompt](prompts/product.md) guides product synthesis. The [audit prompt](prompts/audit.md) separates the stated outcome, visible evidence and what each case specifies.

The [capture runner](src/capture/mod.rs) is enabled by default. To turn an authorized Mobbin release into an editable product package, point `SPEC_INFERENCE_URL` at a local OpenAI-compatible vision endpoint and run `cargo run --locked -- capture --inventory data/inventory.json`. The runner saves the package, observations and reference IDs under `data/productfronts/`, which Git ignores.

## Change the grammar

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

```sh
cargo run --locked -- grammar          # Print the Swift-style rules
cargo run --locked -- grammar --write  # Refresh both generated files
cargo run --locked -- grammar --check  # Detect stale copies
```

## Library choices

| Library | Decision | Reason |
|---|---|---|
| [cddl-cat](https://docs.rs/cddl-cat/latest/cddl_cat/ast/) | Build time | Parses the CDDL once for both the [JSON Schema](codegen/schema.rs) and [Swift-style grammar](codegen/swift.rs) generators. |
| [jsonschema](https://docs.rs/jsonschema/latest/jsonschema/) | Compiler | Validates documents against the generated Draft 2020-12 schema and values against product-defined schemas. Format checks are enabled. External file and network resolution are disabled. |
| [petgraph](https://docs.rs/petgraph/latest/petgraph/algo/fn.toposort.html) | Compiler | The [flow graph](src/graph.rs) uses topological sorting to detect cycles and order case propagation, and depth-first search to find callers and dependencies. |
| [Ascent](https://docs.rs/ascent/latest/ascent/macro.ascent.html) | Optional `rules` feature | [Datalog rules](src/rules.rs) combine recursive action reachability with checks for missing evidence. |
| [Salsa](https://docs.rs/salsa/latest/salsa/) | Revisit for an editor or watch mode | Incremental queries can reuse results across edits. A single CLI run offers little reuse. |
| [Oxigraph](https://docs.rs/oxigraph/latest/oxigraph/) | Revisit for a shared RDF catalog | SPARQL could join products and external vocabularies once packages have stable identities and an RDF mapping. |
| [Rudof](https://rudof-project.github.io/rudof/) | Revisit for RDF export | SHACL and ShEx could validate exported graphs. JSON Schema already covers the product document. |

Keep reference checks in the compiler. Use rules for review questions that combine several kinds of evidence.

## Tests

The [compiler tests](tests/compiler.rs) validate the [example specifications](examples/README.md) without running the products. `--all-features` adds review and capture tests.

```sh
cargo test --locked --no-default-features
cargo test --locked --all-features
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
```

The [Chromium pagination test](src/capture/browser.rs) is skipped by default and requires `SPEC_TEST_CDP` to point to a local Chromium debugger.
