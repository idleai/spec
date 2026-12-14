# spec

An executable product specification starts with **product → feature → flow**. A product explains who needs it and why. Each feature names a goal. Its flows tell the stories that achieve that goal.

[Read the smallest example](examples/reading-list/main.md) · [Explore a working example](examples/desk-booking/main.md) · [Format](FORMAT.md) · [CDDL source](schema/spec.cddl) · [Swift-style grammar](schema/spec.grammar) · [JSON Schema](schema/spec.schema.json)

```yaml
format: spec/product
product:
  name: Later
  purpose: Help readers put an article aside and find it again on another device.
  people:
    reader: A person signed in to the same account on both devices.
features:
  reading-list:
    goal: Keep one copy of each article I want to read.
    flows:
      save-article:
        actor: reader
        story: Save an article and return to it later.
        steps:
          - save: Choose Save on the article.
          - reopen: Open the reading list on another device.
        checks:
          saved-once: Saving the same article twice leaves one entry that opens the original article.
```

## Try it locally

Use stable Rust 1.89 or later with a native linker. Node.js 18 or later runs the JavaScript example adapter. Once Cargo has fetched the locked dependencies, the examples run offline.

```sh
cargo build --locked
cargo run --locked -- check --pairs
cargo run --locked -- impact examples/desk-booking/main.yaml read-booking
cargo run --locked -- project examples/desk-booking/main.yaml --out build/daydesk
node examples/desk-booking/adapter.mjs build/daydesk
```

Daydesk reserves a desk on the web, reads and cancels the booking on iOS, and lets a coworker claim the released desk. A second case checks that another member cannot read or cancel the booking. The [adapter](examples/desk-booking/adapter.mjs) implements those behaviors in memory.

The projector writes portable `state.yaml` and `state.json` documents, shared types and action stubs, platform navigation, screen shells and an acceptance harness. The starter still needs an implementation of its actions and interfaces. Choose a new output directory for each build.

## Author a product

1. Write the purpose, people, feature goals and flow stories in `main.yaml` or typed `main.md`. A single file is sufficient.
2. Add steps and observable checks. Reuse flows by ID. One shared flow can have different web and mobile implementations.
3. Add platform files, a shared model or executable examples when a decision needs that detail. The entry references them. The portable export embeds them.

The converter prints to standard output unless you request a sibling update with `--write`. The chosen input is authoritative for that operation.

```sh
cargo run --locked -- convert examples/reading-list/main.yaml
cargo run --locked -- convert examples/desk-booking/main.md --write
cargo run --locked -- check examples/desk-booking --pairs
cargo run --locked -- check build/daydesk/state.yaml
```

`check` accepts files and directories. With no path it checks the included examples. A pair must agree on content and on feature, flow and step order. The command checks references and types. Run the cases against an adapter to test behavior.

## Query the specification

The [Rust library](src/lib.rs) and CLI share the same resolver. The graph has one node per shared flow. Calling `impact` on `read-booking` returns both Daydesk features, all three flows, both cases and both mapped platforms. The optional `rules` feature adds a Datalog review of missing evidence.

```sh
cargo run --locked --features rules -- review examples/reading-list/main.yaml examples/desk-booking/main.md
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
