# spec

`spec` is a format for **spec-driven development**. Our goal is to build a library of static product blueprints that humans and AI agents can read, refine and use as a shared source of truth for what to build.

**[Write your first spec by hand](tutorial/README.md)** · [Format reference](FORMAT.md) · [Example products](examples/README.md) · [Standards comparison](STANDARDS.md)

The format is **`idle-spec/0.1.1`**. Use `format` to identify the grammar and document kind. Set the optional top-level `version` yourself when you publish a revision of your spec. [Format version](FORMAT.md#format-version)

In `main.yaml`, flows describe what each role does and define the actions that read or change state. An optional shared model defines types, [action templates](FORMAT.md#action-templates), storage, services, context and sources. Write these fields under `model` or point to a separate file with `model: {file: model.yaml}`. [Shared model](FORMAT.md#shared-model)

The CLI checks structure, references, permissions and types without running the product. The [Rust library](src/lib.rs) also traces dependencies and exports self-contained packages.

## Author a product

[Write Matchday from scratch](tutorial/README.md). Follow one European football match from the live scores list to the final whistle. A goal arrives twice, a correction arrives while the fan is offline and an old message threatens to put the goal back.

Start with the fan’s first question. How long have they played, and who’s winning? Create `my-matchday/` at the repository root and save the first draft as `my-matchday/main.yaml`.

```yaml
format: idle-spec/0.1.1/product
version: "1.0.0"
product:
  name: Matchday
  purpose: Help fans follow live European football scores.
  roles:
    fan: Someone following a match.

features:
  live-scores:
    goal: See the current score without refreshing the page.
    links:
      - https://design.example/matchday#live-scores
    flows:
      show-score:
        as: fan
        story: Open a match and follow the score as play continues.
        steps:
          - read: Look at the match clock and both teams’ scores.
        checks:
          score-line: At 67 minutes, show Lisbon Athletic 1–1 Rotterdam Union.
```

Check it with stable Rust 1.89 or later and a native linker.

```sh
cargo run --locked -- check my-matchday
```

This first draft has one feature, one flow and no actions. In the tutorial you’ll add the match clock, typed reads, action templates, a command for the score feed, a two-screen web journey and an HTTP API. [Continue the tutorial](tutorial/README.md#2-decide-what-a-score-must-tell-you) · [Finished spec](tutorial/matchday/main.yaml)

```sh
cargo run --locked -- check tutorial/matchday
```

## Check a specification

`spec check <path>` takes a product or workspace `.yaml` file, or a directory. It searches directories recursively for `workspace.yaml` and `main.yaml`. Pass a differently named manifest such as [`examples/open-source.yaml`](examples/open-source.yaml) directly. Each valid product gets a summary of its features, flows and actions.

The [15 examples](examples/README.md) include ten visual products with web and iOS screens and [five non-visual products](examples/README.md#non-visual-products) with flows and a shared model. From the repository root, check a single product or the whole collection.

```sh
cargo run --locked -- check examples/eventbrite/main.yaml
cargo run --locked -- check examples/open-source.yaml
cargo run --locked -- check examples
```

In Eventbrite’s [`check-in-ticket` flow](examples/eventbrite/main.yaml#L280-L332), staff scan the same ticket twice. The second call takes the ticket ID from the first result and expects the `already_used` error. The `scanTicket` command identifies the ticket it changes and sets its `used` field to `true`.

## Link to related work

A feature can start with a goal and a link to a shared canvas, issue or document. Add flows as the team works out the behavior.

```yaml
format: idle-spec/0.1.1/product
product:
  name: Matchday
  purpose: Help fans follow live European football scores.
  roles: {fan: Someone following a match.}
features:
  score-updates:
    goal: Explain why the score changed while the fan was offline.
    links:
      - title: Reconnect journey
        url: https://design.example/matchday#reconnect
      - code: ../src/score.rs#L15-L29
      - test: ../tests/score.rs#L42
```

Use a web URL or a path relative to the YAML file. You can give a link a `title` and `url`, or use `code` and `test` to point to specific lines. The compiler checks the syntax offline and preserves the targets as written. [Tutorial](tutorial/README.md#16-link-designs-to-behavior) · [Link syntax](FORMAT.md#links)

## Export an API

Give an action or flow an optional `api`. Eventbrite defines the scan endpoint on `scanTicket` and links `buy-ticket` to a shared operation with `api: {ref: admission/purchase}`. The purchase response contains both the order and its ticket. Two scans exercise the same operation. [HTTP mappings](FORMAT.md#api-operations) · [Eventbrite](examples/eventbrite/main.yaml)

```sh
cargo run --locked -- api examples/eventbrite
cargo run --locked -- openapi examples/eventbrite --api admission -o openapi.json
cargo run --locked -- swagger examples/eventbrite --api admission -o swagger.json
```

`api` prints the typed surface, reachable schemas, owners and call sites. `openapi` and `swagger` produce OpenAPI 3.1 and Swagger 2.0 JSON. Use `--product` for a workspace member and `--api` to select among multiple API groups. Omit `-o` to print the document.

In Matchday, a flow and an action share a PUT. A second flow defines a GET inline and assembles the reply from two calls. Follow the correction through a lost receipt, a stale write and two refreshes. [Build the scores API](tutorial/README.md#12-give-the-feed-and-the-phone-one-api) · [Generate both descriptions](tutorial/README.md#14-generate-the-api-descriptions)

## Five open-source products

The [five reviewed specs](examples/README.md#non-visual-products) contain **67 features, 544 flows, 459 actions and 652 distinct checks**. Each product’s `main.yaml` includes the reviewed changes from the latest [source reconciliation](#reconcile-from-source).

| Product | Behavior to follow |
|---|---|
| [Docker Compose](examples/docker-compose/main.yaml#L592-L628) | With several conflicting flags, Compose reports a negative timeout first. At zero, it reports the attachment conflict. |
| [Redis](examples/redis/main.yaml#L1037-L1053) | Subtracting one from an out-of-range balance fails and leaves the stored string intact. |
| [pandas](examples/pandas/main.yaml#L994-L1023) | A many-to-one join rejects duplicate customer IDs. The retry uses a corrected table. |
| [Kubernetes](examples/kubernetes/main.yaml#L786-L819) | A scale wait can finish when another writer changes the desired count, even if the rollout is incomplete. |
| [GitHub Actions runner](examples/github-actions-runner/main.yaml#L2181-L2188) | The runner reads a multiline value even when the closing delimiter has no trailing newline. |

The [original Phase 1–3 study](examples/PHASES.md) explains the grammar experiments. The separate [interface inventory](examples/reconciliation/README.md#expand-the-typed-interfaces) covers 3,535 entries and distinguishes related checks from checks that actually apply to each action.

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

`cargo test --locked` checks the [15 product packages](examples/README.md) and compiles each YAML example in this README. It rebuilds [Matchday](tutorial/README.md) at each checkpoint and compares the [format guide](FORMAT.md) excerpts with the example products. Use `--workspace` to include Mobbin capture and source reconciliation.

```sh
cargo test --locked --workspace
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
```

## Checklist for drafting a new spec

- [ ] Create `my-product/main.yaml` using the [Matchday draft](#author-a-product).
- [ ] Name the product, explain what it does and list the roles that use it.
- [ ] Pick one feature and state its goal.
- [ ] Write one flow showing how a role reaches that goal, step by step.
- [ ] Add a check for the result, such as “A second delivery of the same goal leaves the score at 2–1.”
- [ ] Run `cargo run --locked -- check my-product` from the repository root.

See the [format guide](FORMAT.md) when you need actions, shared types or platform screens.
