# spec

An executable product specification starts with **product → feature → flow**. A product explains who needs it and why. Each feature names a goal. Its flows tell the stories that achieve that goal.

[Ten product examples](examples/README.md) · [Read Eventbrite](examples/eventbrite/main.md) · [Format](FORMAT.md) · [CDDL source](schema/spec.cddl) · [Swift-style grammar](schema/spec.grammar) · [JSON Schema](schema/spec.schema.json)

Start with one flow. This standalone example describes how an attendee finds an issued ticket. The [full Eventbrite package](examples/eventbrite/main.yaml) connects it to purchase, cancellation and admission.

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

## Try it locally

Use stable Rust 1.89 or later with a native linker. Node.js 18 or later runs the local JavaScript adapters. Once Cargo has fetched the locked dependencies, the examples run offline.

```sh
cargo build --locked
cargo run --locked -- check --pairs
cargo run --locked -- impact examples/eventbrite/main.yaml retrieve-ticket
cargo run --locked -- project examples/eventbrite/main.yaml --out build/eventbrite
node examples/eventbrite/adapter.mjs build/eventbrite
```

The first [case](examples/eventbrite/examples.yaml) publishes an event on the web, places an order on iOS and uses the returned IDs to retrieve and scan the ticket. The [adapter](examples/eventbrite/adapter.mjs) admits the holder once and rejects the second scan. All six cases run in memory.

The projector writes portable `state.yaml` and `state.json` documents, shared types and action stubs, platform navigation, screen shells and an acceptance harness. The starter still needs an implementation of its actions and interfaces. Choose a new output directory for each build.

## Author a product

1. Write the purpose, people, feature goals and flow stories in `main.yaml` or typed `main.md`. A single file is sufficient.
2. Add steps and observable checks. Reuse flows by ID. One shared flow can have different web and mobile implementations.
3. Add platform files, a shared model or executable examples when a decision needs that detail. The entry references them. The portable export embeds them.

The converter prints to standard output unless you request a sibling update with `--write`. The chosen input is authoritative for that operation.

```sh
cargo run --locked -- convert examples/duolingo/main.yaml
cargo run --locked -- convert examples/eventbrite/main.md --write
cargo run --locked -- check examples/eventbrite --pairs
cargo run --locked -- check build/eventbrite/state.yaml
```

`check` accepts files and directories. With no path it checks [all ten product packages](examples/README.md). A pair must agree on content and on feature, flow and step order. The command checks references and types. Run the cases against an adapter to test behavior.

## Query the specification

The [Rust library](src/lib.rs) and CLI share the same resolver. The graph has one node per shared flow. Changing `retrieve-ticket` affects both `buy-ticket` and its caller `run-admission`. The impact report lists their two features, related cases and mapped platforms. The optional `rules` feature adds a Datalog review of missing evidence.

```sh
cargo run --locked --features rules -- review examples/duolingo/main.yaml examples/eventbrite/main.md
```

See [semantic operations](docs/semantics.md) for query semantics, the Rust API, and the library comparison. For just the compiler and graph, build with `cargo build --locked --no-default-features`.

## Work from evidence

The [authoring prompt](prompts/product.md) guides product synthesis. The [audit prompt](prompts/audit.md) separates the stated outcome, visible evidence and what a test asserts.

The [capture runner](docs/capture.md), enabled by default, turns an authorized Mobbin release into a product package using a local vision model. It retains derived observations and reference IDs. Private research, endpoint configuration and generated outputs belong under ignored `data/` or `build/`.

## Change the grammar

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

```sh
cargo run --locked -- grammar          # Print the Swift-style rules
cargo run --locked -- grammar --write  # Refresh both generated files
cargo run --locked -- grammar --check  # Detect stale copies
```

## Verify changes

```sh
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --no-default-features
```

The capture tests use synthetic images and a loopback model fixture. The optional [Chromium test](docs/capture.md) uses a separate local browser. The adapter test runs when Node.js is available.
