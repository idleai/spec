# spec

`spec` is a format for **spec-driven development**. Our goal is to build a library of static product blueprints that humans and AI agents can read, refine and use as a shared source of truth for what to build.

**[Write your first spec by hand](tutorial/README.md)** · [Format reference](FORMAT.md) · [Example products](examples/README.md)

The first format version is **`idle-spec/0.1`**. Start a product with `format: idle-spec/0.1/product`. A [workspace or module](FORMAT.md#format-version) uses the same version with its own document kind.

Each blueprint should capture as much product behavior as possible in files you can review without running the application. In `main.yaml`, flows describe what each role does and define the actions that read or change state. An optional [shared model](FORMAT.md#shared-model) defines types, storage, services, context and sources. Write these fields under `model` or point to a separate file with `model: {file: model.yaml}`.

The CLI checks structure, references, permissions and types without running the product. The [Rust library](src/lib.rs) also traces dependencies and exports self-contained packages.

In this small version of [Eventbrite’s ticket flow](examples/eventbrite/main.yaml), an attendee looks up a ticket by order ID. The `retrieveTicket` query inherits the flow’s `matching-ticket` check. Save the block as `my-product/main.yaml`.

```yaml
format: idle-spec/0.1/product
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
        inputs: {order: Id}
        returns: finish
        steps:
          - start: Open the upcoming tickets list.
          - finish:
              intent: Read the ticket with its admission code.
              perform: retrieveTicket
              inputs: {order: {input: order}}
              expect: {check: matching-ticket}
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

`spec check <path>` takes a product or workspace `.yaml` file, or a directory. It searches directories recursively for `workspace.yaml` and `main.yaml`. Pass a differently named manifest such as [`examples/open-source.yaml`](examples/open-source.yaml) directly. Each valid product gets a summary of its features, flows and actions.

Use stable Rust 1.89 or later and a native linker. The [15 examples](examples/README.md) include ten visual products with web and iOS screens and [five non-visual products](examples/README.md#non-visual-products) with flows and a shared model. From the repository root, check a single product or the whole collection.

```sh
cargo run --locked -- check examples/eventbrite/main.yaml
cargo run --locked -- check examples/open-source.yaml
cargo run --locked -- check examples
```

In Eventbrite’s [`check-in-ticket` flow](examples/eventbrite/main.yaml#L274-L313), staff scan the same ticket twice. The second call takes the ticket ID from the first result and expects the `already_used` error. The `scanTicket` command identifies the ticket it changes and sets its `used` field to `true`.

### Five open-source products

The [five reviewed specs](examples/README.md#non-visual-products) contain **67 features, 544 flows, 459 actions and 652 distinct checks**. Each product’s `main.yaml` includes the reviewed changes from the latest [source reconciliation](#reconcile-from-source).

| Product | Behavior to follow |
|---|---|
| [Docker Compose](examples/docker-compose/main.yaml#L670-L706) | With several conflicting flags, Compose reports a negative timeout first. At zero, it reports the attachment conflict. |
| [Redis](examples/redis/main.yaml#L1043-L1059) | Subtracting one from an out-of-range balance fails and leaves the stored string intact. |
| [pandas](examples/pandas/main.yaml#L1017-L1046) | A many-to-one join rejects duplicate customer IDs. The retry uses a corrected table. |
| [Kubernetes](examples/kubernetes/main.yaml#L798-L831) | A scale wait can finish when another writer changes the desired count, even if the rollout is incomplete. |
| [GitHub Actions runner](examples/github-actions-runner/main.yaml#L2189-L2196) | The runner reads a multiline value even when the closing delimiter has no trailing newline. |

The [original Phase 1–3 study](examples/PHASES.md) explains the grammar experiments. The separate [interface inventory](examples/reconciliation/README.md#expand-the-typed-interfaces) covers 3,535 entries and distinguishes related checks from checks that actually apply to each action.

## Author a product

The [step-by-step tutorial](tutorial/README.md) builds Coffee Card from a blank file. It covers the questions to ask, the rules to write, how to check a failed scan and how to connect a web screen. Here is a short version you can try in one file.

Imagine a café that gives customers one stamp per paid order. Sometimes the register retries a request after a timeout. How do you make sure the same order never earns two stamps?

Create a `coffee/` directory at the repository root and save this as `coffee/main.yaml`. The `stampOrder` command inherits the flow’s `one-per-order` check. Both [typed calls](FORMAT.md#typed-calls) pass the same literal order ID and expect the same stamp count.

```yaml
format: idle-spec/0.1/product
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
        story: Retry a paid order after the register loses the first response.
        when: The card is empty and order A42 has been paid.
        steps:
          - stamp:
              perform: stampOrder
              inputs: {order: {value: A42}}
              expect: {result: 1}
          - retry:
              perform: stampOrder
              inputs: {order: {value: A42}}
              expect: {result: 1}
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

The summary should report one feature, one flow and one action. Try changing the second result to `-1`. The compiler rejects it because `StampCount` has a minimum of zero. A result of `2` would pass the type check even though it violates the rule. Verifying the count requires running the implementation.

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

The [spec-reconciler crate](crates/reconciler/README.md) reads pinned Git checkouts, proposes rules for a user goal and searches for counterexamples. The default [`decisions-v3` strategy](crates/reconciler/README.md#typed-cases) can propose a call with concrete inputs and an expected outcome alongside a check. The compiler validates each proposed edit before publication.

The [five-product review](examples/reconciliation/README.md#typed-cases-from-pr-6) maps all 45 proposals to the checks in the primary examples. We folded 18 proposals into existing checks and added 27 distinct checks, 11 flows and one query.

To reproduce the proposals before human review, follow the [offline replay instructions](examples/reconciliation/README.md#reproduce-the-generated-proposals). Use `--replay v3` for typed cases or `--replay v2` for the earlier check-only run.

## Change the grammar

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

`cargo test --locked` compares the checked-in copies with the build outputs. If they differ, copy `spec.grammar` and `spec.schema.json` from the directory shown in the test failure into `schema/`.

## Library choices

| Library | Decision | Reason |
|---|---|---|
| [cddl-cat](https://docs.rs/cddl-cat/latest/cddl_cat/ast/) | Build time | Parses the CDDL once for both the [JSON Schema](codegen/schema.rs) and [Swift-style grammar](codegen/swift.rs) generators. |
| [jsonschema](https://docs.rs/jsonschema/latest/jsonschema/) | Compiler | Validates documents against the generated Draft 2020-12 schema and checks literal inputs, expected results and field transitions against declared types. Format checks are enabled. External file and network resolution are disabled. |
| [petgraph](https://docs.rs/petgraph/latest/petgraph/algo/fn.toposort.html) | Compiler | The [flow graph](src/graph.rs) uses topological sorting to detect cycles and depth-first search to find callers and dependencies. |
| [Salsa](https://docs.rs/salsa/latest/salsa/) | Revisit for an editor or watch mode | Incremental queries can reuse results across edits. A single CLI run offers little reuse. |
| [Oxigraph](https://docs.rs/oxigraph/latest/oxigraph/) | Revisit for a shared RDF catalog | SPARQL could join products and external vocabularies once packages have stable identities and an RDF mapping. |
| [Rudof](https://rudof-project.github.io/rudof/) | Revisit for RDF export | SHACL and ShEx could validate exported graphs. JSON Schema already covers the product document. |

## Tests

`cargo test --locked` checks the [15 product packages](examples/README.md), compiles each YAML example in this README, rebuilds the [tutorial](tutorial/README.md) in stages and compares the [format guide](FORMAT.md) YAML excerpts with Eventbrite and Docker Compose. Use `--workspace` to include Mobbin capture and source reconciliation.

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
