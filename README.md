# spec

[![Version 0.1.2](https://img.shields.io/badge/version-0.1.2-blue)](FORMAT.md#format-version) ![Preview](https://img.shields.io/badge/preview-red)

`idle-spec` is a structured spec format (`.yaml`). Its hope is to replace our agents littering markdown for specifications and inflate derived structure such as base project scaffolds and API surfaces. Skim over [schema/spec.cddl](schema/spec.cddl) and read through the [tutorial/README.md](tutorial/README.md)

Three tools can reconcile an idle-spec product.

* [spec-reconciler](crates/reconciler/README.md) reads source code.
* [spec-mobbin](crates/mobbin/README.md) reads Mobbin references.
* [spec-explorer](crates/explorer/README.md) observes live web and iOS interactions and can save [visual flows](crates/explorer/README.md#review-screenshots-alongside-the-spec).

## Validation

`spec check <path>` takes a product or workspace `.yaml` file, or a directory. It searches directories recursively for `workspace.yaml` and `main.yaml`. Pass a differently named manifest such as [`examples/open-source.yaml`](examples/open-source.yaml) directly. Each valid product gets a summary of its features, flows and actions.

The [example collection](examples/README.md) covers five open-source products. Each package includes a shared model and links to pinned source code and tests. Check one product, the workspace manifest or the entire directory.

```sh
cargo run --locked -- check examples/docker-compose/main.yaml
cargo run --locked -- check examples/open-source.yaml
cargo run --locked -- check examples
```

For a product with screens, follow the [Matchday web journey](tutorial/matchday/web.yaml) or check the [Daydesk web and iOS fixture](tests/fixtures/desk-booking/main.yaml) with `cargo run --locked -- check tests/fixtures/desk-booking`.

### Command-line interfaces

An optional [`cli` section](FORMAT.md#command-line-interfaces) in a product or module connects terminal commands to flows and actions. The [Matchday workspace](tutorial/workspace.yaml) adds a [terminal module](tutorial/cli.yaml) to the existing product. Check the bindings and export the command tree, input types and outcomes as JSON.

```sh
cargo run --locked -- check tutorial
cargo run --locked -- cli tutorial --product matchday
```

Version 0.1.2 also reads 0.1.1 products, modules and workspaces. Existing documents need no migration.

### Examples

The [five reviewed specs](examples/README.md#products) contain **67 features, 544 flows, 459 actions and 652 distinct checks**. Each product’s `main.yaml` includes the reviewed changes from the [source reconciliation](examples/reconciliation/README.md).

| Product | Behavior to follow |
|---|---|
| [Docker Compose](examples/docker-compose/main.yaml#L592-L628) | With several conflicting flags, Compose reports a negative timeout first. At zero, it reports the attachment conflict. |
| [Redis](examples/redis/main.yaml#L1037-L1053) | Subtracting one from an out-of-range balance fails and leaves the stored string intact. |
| [pandas](examples/pandas/main.yaml#L994-L1023) | A many-to-one join rejects duplicate customer IDs. The retry uses a corrected table. |
| [Kubernetes](examples/kubernetes/main.yaml#L786-L819) | A scale wait can finish when another writer changes the desired count, even if the rollout is incomplete. |
| [GitHub Actions runner](examples/github-actions-runner/main.yaml#L2181-L2188) | The runner reads a multiline value even when the closing delimiter has no trailing newline. |

The [historical study](examples/PHASES.md) explains how typed calls and keyed changes were tested. The separate [interface inventory](examples/reconciliation/README.md#expand-the-typed-interfaces) covers 3,535 entries and distinguishes related checks from checks that actually apply to each action.

## Change the grammar

The grammar defines which fields a spec accepts and how they nest. The [Rust compiler](src/lib.rs) resolves references and checks types across declarations.

1. Edit the relevant rule in [schema/spec.cddl](schema/spec.cddl).
2. Run `cargo test --locked` from the repository root. Cargo [generates](codegen/main.rs) the JSON Schema and Swift-style grammar, and the tests compare them with the copies in `schema/`.
3. If `grammar_outputs_match_the_source` reports a stale file, copy both `spec.schema.json` and `spec.grammar` from the directory it prints into `schema/`. Rerun the tests and commit all three files together.

## Checklist for drafting a new spec

- [ ] Create `my-product/main.yaml`.
- [ ] Name the product, explain what it does and list the roles that use it.
- [ ] Pick one feature and state its goal.
- [ ] Write one flow showing how a role reaches that goal, step by step.
- [ ] Add a check for the result, such as “A second delivery of the same goal leaves the score at 2–1.”
- [ ] Run `cargo run --locked -- check my-product` from the repository root.

See the [format guide](FORMAT.md) when you need actions, shared types or platform screens.

## License

This project is available under the [MIT License](LICENSE).
