# spec

`spec` is a format for **spec-driven development**. Our goal is to build a library of static product blueprints that humans and AI agents can read, refine and use as a shared source of truth for what to build.

Each blueprint should capture as much product behavior as possible in files you can review without running the application. In `main.yaml`, flows describe what each role does and define the actions that read or change state. An optional [shared model](FORMAT.md#shared-model) defines types, storage, services, context and sources. Write these fields under `model` or point to a separate file with `model: {file: model.yaml}`.

The CLI validates blueprints. The [Rust library](src/lib.rs) also supports dependency analysis and self-contained exports.

In this small version of [Eventbrite’s ticket flow](examples/eventbrite/main.yaml), an attendee looks up a ticket by order ID. The `retrieveTicket` query inherits the flow’s `matching-ticket` check. Save the block as `my-product/main.yaml`.

```yaml
format: spec/product
product:
  name: Eventbrite
  purpose: Help attendees find the right ticket at the door.
  roles:
    attendee: A person with an upcoming event ticket.
features:
  get-and-manage-tickets:
    goal: Give attendees access to their tickets.
    flows:
      retrieve-ticket:
        as: attendee
        story: Find an upcoming order and open the admission code for its ticket.
        steps:
          - start: Open the upcoming tickets list.
          - finish:
              intent: Read the ticket with its admission code.
              perform: retrieveTicket
        checks:
          matching-ticket: The code belongs to the selected event and ticket type.
        actions:
          retrieveTicket:
            kind: query
            allow: [attendee]
            inputs: {order: Id}
            result: Ticket
model:
  types:
    Id: {type: string, minLength: 1}
    Ticket: {type: object, required: [id, order, used]}
```

## Check a specification

`spec check <path>` takes one YAML entry or directory. For a directory it looks for `workspace.yaml` and `main.yaml` recursively. Each workspace member is checked once with the modules selected by its manifest. Each valid package gets a summary of its features, flows and actions.

Use stable Rust 1.89 or later and a native linker. The [15 examples](examples/README.md) include ten visual products with web and iOS screens and [five non-visual products](examples/README.md#non-visual-products) with flows and a shared model. From the repository root, check a single product or the whole collection.

```sh
cargo run --locked -- check examples/eventbrite/main.yaml
cargo run --locked -- check examples/docker-compose
cargo run --locked -- check examples
```

In Eventbrite’s [`check-in-ticket` flow](examples/eventbrite/main.yaml), `scanTicket` allows staff to admit a ticket holder. The action connects a second scan’s `already_used` error to the check that prevents a second admission.

In Docker Compose’s [`wait-for-database` flow](examples/docker-compose/main.yaml), Compose reads the database health and decides whether to wait, proceed or fail startup. The [model](examples/docker-compose/model.yaml) links those checks to the implementation and its tests.

A [typed call](FORMAT.md#typed-calls) can bind a literal input, pass part of a result to the next step, specify a local outcome and identify the record a command changes. These annotations are optional.

The [Phase 1–3 comparison](examples/PHASES.md) follows five open-source products through 524 reviewed flows and 3,535 interface entries. It includes the [baseline review](examples/ANALYSIS.md), repeated compiler experiments and instructions for generating the expanded YAML packages from pinned source.

## Author a product

Imagine a café that gives customers one stamp per paid order. Sometimes the register retries a request after a timeout. How do you make sure the same order never earns two stamps?

Create a `coffee/` directory at the repository root and save this as `coffee/main.yaml`. The `stampOrder` command inherits the flow’s `one-per-order` check. Only a barista can perform it. The inline model defines its input and result types.

```yaml
format: spec/product
product:
  name: Coffee Card
  purpose: Help regulars earn a free coffee.
  roles:
    barista: A staff member scanning paid orders.
features:
  loyalty:
    goal: Give the customer one stamp per paid order.
    flows:
      earn-stamp:
        as: barista
        story: Scan a receipt and show the customer their stamp count.
        steps:
          - scan: Read the order ID from the receipt.
          - stamp: {perform: stampOrder}
        checks:
          one-per-order: Scanning the same receipt again leaves the count unchanged.
        actions:
          stampOrder:
            kind: command
            allow: [barista]
            inputs: {order: OrderId}
            result: StampCount
model:
  types:
    OrderId: {type: string}
    StampCount: {type: integer, minimum: 0}
```

Check the package from the repository root.

```sh
cargo run --locked -- check coffee
```

The summary should report one feature, one flow and one action. See the [format guide](FORMAT.md) for separate model files and platform mappings.

When actions in different flows follow a common rule, [share an action contract](FORMAT.md#shared-action-contracts) with `extends` and `with`. The [Redis example](tools/reuse/redis/main.yaml) distinguishes an absent key from an empty position.

## Products in a monorepo

The [Kubernetes workspace](workspaces/kubernetes/workspace.yaml) shares one [label selector module](workspaces/kubernetes/modules/labels.yaml) between [kubectl](workspaces/kubernetes/kubectl/main.yaml) and the [API server](workspaces/kubernetes/apiserver/main.yaml). Their responses to a malformed selector differ. Each product defines its own response and can reuse the same local check ID.

```sh
cargo run --locked -- check workspaces/kubernetes
cargo run --locked -- check workspaces/kubernetes --product kubectl
```

See [workspaces and modules](FORMAT.md#workspaces-and-modules) for file layout, scope and collision rules. The [example guide](workspaces/kubernetes/README.md) shows how to count overlapping source links once.

## Capture from Mobbin

The separate [spec-mobbin crate](crates/mobbin/README.md) turns authorized Mobbin releases into editable product packages.

## Reconcile from source

The [spec-reconciler crate](crates/reconciler/README.md) reads pinned Git checkouts and can replay a run offline. For each product in the [open-source workspace](examples/open-source.yaml), it starts with a user goal, proposes a rule across declarations and searches for counterexamples before adding a check. See the [Docker Compose walkthrough](examples/docker-compose/README.md) or [replay the five-product review](examples/reconciliation/README.md). Source links measure how much production code a reader can reach from a spec.

## Change the grammar

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

`cargo test --locked` compares the checked-in copies with the build outputs. If they differ, copy `spec.grammar` and `spec.schema.json` from the directory shown in the test failure into `schema/`.

## Library choices

| Library | Decision | Reason |
|---|---|---|
| [cddl-cat](https://docs.rs/cddl-cat/latest/cddl_cat/ast/) | Build time | Parses the CDDL once for both the [JSON Schema](codegen/schema.rs) and [Swift-style grammar](codegen/swift.rs) generators. |
| [jsonschema](https://docs.rs/jsonschema/latest/jsonschema/) | Compiler | Validates documents against the generated Draft 2020-12 schema and state changes against the declared field types. Format checks are enabled. External file and network resolution are disabled. |
| [petgraph](https://docs.rs/petgraph/latest/petgraph/algo/fn.toposort.html) | Compiler | The [flow graph](src/graph.rs) uses topological sorting to detect cycles and depth-first search to find callers and dependencies. |
| [Salsa](https://docs.rs/salsa/latest/salsa/) | Revisit for an editor or watch mode | Incremental queries can reuse results across edits. A single CLI run offers little reuse. |
| [Oxigraph](https://docs.rs/oxigraph/latest/oxigraph/) | Revisit for a shared RDF catalog | SPARQL could join products and external vocabularies once packages have stable identities and an RDF mapping. |
| [Rudof](https://rudof-project.github.io/rudof/) | Revisit for RDF export | SHACL and ShEx could validate exported graphs. JSON Schema already covers the product document. |

## Tests

`cargo test --locked` checks the [15 product packages](examples/README.md), compiles each YAML example in this README and compares the [format guide](FORMAT.md) excerpts with Eventbrite. Use `--workspace` to include Mobbin capture and source reconciliation.

```sh
cargo test --locked --workspace
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
```

## Checklist for drafting a new spec

- [ ] Create `my-product/main.yaml` using the [ticket example](#spec).
- [ ] Name the product, explain what it does and list the roles that use it.
- [ ] Pick one feature and state its goal.
- [ ] Write one flow showing how a role reaches that goal, step by step.
- [ ] Add a check for the result, such as “The ticket matches the selected order.”
- [ ] Run `cargo run --locked -- check my-product` from the repository root.

See the [format guide](FORMAT.md) when you need actions, shared types or platform screens.
