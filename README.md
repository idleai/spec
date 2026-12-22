# spec

[![Version 0.1.1](https://img.shields.io/badge/version-0.1.1-blue)](FORMAT.md#format-version) ![Preview](https://img.shields.io/badge/preview-red)

`spec` is a YAML format and Rust validator for **spec-driven development**. Write down what a product should do, follow how data moves between steps and check the specification without running the product.

**[Write your first spec by hand](tutorial/README.md)** · [Format reference](FORMAT.md) · [Example products](examples/README.md) · [Standards comparison](STANDARDS.md)

The format is **`idle-spec/0.1.1`**. Use `format` to identify the grammar and document kind. Set the optional top-level `version` yourself when you publish a revision of your spec. [Format version](FORMAT.md#format-version)

In `main.yaml`, flows describe what each role does and define the actions that read or change state. An optional shared model defines types, [action templates](FORMAT.md#action-templates), storage, services, context and sources. Write these fields under `model` or point to a separate file with `model: {file: model.yaml}`. [Shared model](FORMAT.md#shared-model)

The CLI checks structure, references, permissions and types. The [Rust library](src/lib.rs) also traces dependencies and exports self-contained packages.

## Quick start

Run from the repository root with Rust 1.89 or later, Cargo and a native linker. Cargo downloads any missing dependencies on the first build.

```sh
cargo run --locked -- check tutorial/matchday
```

The finished tutorial reports **3 features, 11 flows and 4 actions**. No browser, model server or upstream checkout is needed.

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

Check your draft from the repository root.

```sh
cargo run --locked -- check my-matchday
```

This first draft has one feature, one flow and no actions. In the tutorial you’ll add the match clock, typed reads, action templates, a command for the score feed, a two-screen web journey and an HTTP API. [Continue the tutorial](tutorial/README.md#2-decide-what-a-score-must-tell-you) · [Finished spec](tutorial/matchday/main.yaml)

## Check a specification

`spec check <path>` takes a product or workspace `.yaml` file, or a directory. It searches directories recursively for `workspace.yaml` and `main.yaml`. Pass a differently named manifest such as [`examples/open-source.yaml`](examples/open-source.yaml) directly. Each valid product gets a summary of its features, flows and actions.

The [example collection](examples/README.md) covers five open-source products. Each package includes a shared model and links to pinned source code and tests. Check one product, the workspace manifest or the entire directory.

```sh
cargo run --locked -- check examples/docker-compose/main.yaml
cargo run --locked -- check examples/open-source.yaml
cargo run --locked -- check examples
```

For a product with screens, follow the [Matchday web journey](tutorial/matchday/web.yaml) or check the [Daydesk web and iOS fixture](tests/fixtures/desk-booking/main.yaml) with `cargo run --locked -- check tests/fixtures/desk-booking`.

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

Give an action or flow an optional `api`. [Matchday](tutorial/matchday/main.yaml) exposes `sync-match` as a GET and shares a PUT between the `publish-score` flow and its `publishScore` action. [HTTP mappings](FORMAT.md#api-operations)

```sh
cargo run --locked -- api tutorial/matchday
cargo run --locked -- openapi tutorial/matchday --api scores -o openapi.json
cargo run --locked -- swagger tutorial/matchday --api scores -o swagger.json
```

`api` prints the typed surface, reachable schemas, owners and call sites. `openapi` and `swagger` produce OpenAPI 3.1 and Swagger 2.0 JSON. Use `--product` for a workspace member and `--api` to select among multiple API groups. Omit `-o` to print the document.

Follow the correction through a lost receipt, a stale write and two refreshes. [Build the scores API](tutorial/README.md#12-give-the-feed-and-the-phone-one-api) · [Generate both descriptions](tutorial/README.md#14-generate-the-api-descriptions)

## Five open-source products

The [five reviewed specs](examples/README.md#products) contain **67 features, 544 flows, 459 actions and 652 distinct checks**. Each product’s `main.yaml` includes the reviewed changes from the [source reconciliation](#reconcile-from-source).

| Product | Behavior to follow |
|---|---|
| [Docker Compose](examples/docker-compose/main.yaml#L592-L628) | With several conflicting flags, Compose reports a negative timeout first. At zero, it reports the attachment conflict. |
| [Redis](examples/redis/main.yaml#L1037-L1053) | Subtracting one from an out-of-range balance fails and leaves the stored string intact. |
| [pandas](examples/pandas/main.yaml#L994-L1023) | A many-to-one join rejects duplicate customer IDs. The retry uses a corrected table. |
| [Kubernetes](examples/kubernetes/main.yaml#L786-L819) | A scale wait can finish when another writer changes the desired count, even if the rollout is incomplete. |
| [GitHub Actions runner](examples/github-actions-runner/main.yaml#L2181-L2188) | The runner reads a multiline value even when the closing delimiter has no trailing newline. |

The [historical study](examples/PHASES.md) explains how typed calls and keyed changes were tested. The separate [interface inventory](examples/reconciliation/README.md#expand-the-typed-interfaces) covers 3,535 entries and distinguishes related checks from checks that actually apply to each action.

## Products in a monorepo

The [Kubernetes workspace](workspaces/kubernetes/workspace.yaml) shares one [label selector module](workspaces/kubernetes/modules/labels.yaml) between [kubectl](workspaces/kubernetes/kubectl/main.yaml) and the [API server](workspaces/kubernetes/apiserver/main.yaml). Their responses to a malformed selector differ. Each product defines its own response and can reuse the same local check ID.

```sh
cargo run --locked -- check workspaces/kubernetes
cargo run --locked -- check workspaces/kubernetes --product kubectl
```

See [workspaces and modules](FORMAT.md#workspaces-and-modules) for file layout, scope and collision rules. The [example guide](workspaces/kubernetes/README.md) shows how to count overlapping source links once.

## Optional screen capture

[spec-mobbin](crates/mobbin/README.md) generates a package from an authorized release using a local vision endpoint. Supply your own inventory. Capture inputs and generated packages stay under the ignored `data/` directory by default.

## Reconcile from source

The [spec-reconciler crate](crates/reconciler/README.md) reads pinned Git checkouts, proposes rules for a user goal and searches for counterexamples. The default [`decisions-v3` strategy](crates/reconciler/README.md#typed-cases) can propose a call with concrete inputs and an expected outcome alongside a check. The compiler validates each proposed edit before publication.

The [five-product review](examples/reconciliation/README.md#typed-cases) maps all 45 proposals to the checks in the primary examples. We folded 18 proposals into existing checks and added 27 distinct checks, 11 flows and one query.

To reproduce the proposals before human review, see the [offline replay requirements](examples/reconciliation/README.md#reproduce-the-generated-proposals) for the original inputs and pinned checkouts. Use `--replay v3` for typed cases or `--replay v2` for the earlier check-only run.

## Change the grammar

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

`cargo test --locked` compares the checked-in copies with the build outputs. If they differ, copy `spec.grammar` and `spec.schema.json` from the directory shown in the test failure into `schema/`.

## Library choices

| Library | How the project uses it |
|---|---|
| `cddl-cat` | Parses the CDDL once for both the [JSON Schema](codegen/schema.rs) and [Swift-style grammar](codegen/swift.rs) generators. |
| `jsonschema` | Checks documents, literal arguments, expected results and field transitions. [Domain schemas](src/domain.rs) use local references. |
| `petgraph` | The [flow graph](src/graph.rs) uses topological sorting to detect cycles and depth-first search to find callers and dependencies. |

## Development checks

Run the core tests with `cargo test --locked`. They compile the [five example packages](examples/README.md) and README examples, rebuild [Matchday](tutorial/README.md) at each checkpoint and compare the [format guide](FORMAT.md) excerpts with the source YAML.

For the full workspace, install Git, a C toolchain for the parsers, and the Rust `rustfmt` and `clippy` components. The tests use temporary Git repositories and local test servers. The [browser pagination test](crates/mobbin/README.md) runs separately.

```sh
cargo test --locked --workspace --all-targets
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
```

The [interface and comparison tests](tools/test_expansion.py) require Python 3.10 or later and PyYAML. Run `python3 -m unittest tools.test_expansion` from the repository root. The [source studies](examples/PHASES.md#expand-the-current-examples) have additional prerequisites.

## Checklist for drafting a new spec

- [ ] Create `my-product/main.yaml` using the [Matchday draft](#author-a-product).
- [ ] Name the product, explain what it does and list the roles that use it.
- [ ] Pick one feature and state its goal.
- [ ] Write one flow showing how a role reaches that goal, step by step.
- [ ] Add a check for the result, such as “A second delivery of the same goal leaves the score at 2–1.”
- [ ] Run `cargo run --locked -- check my-product` from the repository root.

See the [format guide](FORMAT.md) when you need actions, shared types or platform screens.

## License

This project is available under the [MIT License](LICENSE).
