# spec

[![Version 0.1.1](https://img.shields.io/badge/version-0.1.1-blue)](FORMAT.md#format-version) ![Preview](https://img.shields.io/badge/preview-red)

`idle-spec` is a structured spec format (`.yaml`). Its hope is to replace our agents littering markdown for specifications and inflated derived structure such as base project scaffolds and API surfaces. Skim over [schema/spec.cddl](schema/spec.cddl) and read through the [tutorial/README.md](tutorial/README.md)

There is early tooling to reconcile idle-spec:
* from codebase source: [crates/reconciler](crates/reconciler/README.md)
* from mobbin references: [crates/mobbin](crates/mobbin/README.md)

## Validation

`spec check <path>` takes a product or workspace `.yaml` file, or a directory. It searches directories recursively for `workspace.yaml` and `main.yaml`. Pass a differently named manifest such as [`examples/open-source.yaml`](examples/open-source.yaml) directly. Each valid product gets a summary of its features, flows and actions.

The [example collection](examples/README.md) covers five open-source products. Each package includes a shared model and links to pinned source code and tests. Check one product, the workspace manifest or the entire directory.

```sh
cargo run --locked -- check examples/docker-compose/main.yaml
cargo run --locked -- check examples/open-source.yaml
cargo run --locked -- check examples
```

For a product with screens, follow the [Matchday web journey](tutorial/matchday/web.yaml) or check the [Daydesk web and iOS fixture](tests/fixtures/desk-booking/main.yaml) with `cargo run --locked -- check tests/fixtures/desk-booking`.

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

Edit [schema/spec.cddl](schema/spec.cddl) to change the product structure. Cargo [generates](codegen/main.rs) the validator’s JSON Schema and the Swift-style grammar at build time. The files beside the CDDL are generated copies for review and editor use.

The generator supports the CDDL constructs used here, including named group choices, typed maps, arrays with a repeated final element, string patterns and integer bounds. It reports unsupported constructs during the build. Cross-references and domain type checks stay in the [Rust compiler](src/lib.rs).

`cargo test --locked` compares the checked-in copies with the build outputs. If they differ, copy `spec.grammar` and `spec.schema.json` from the directory shown in the test failure into `schema/`.

## Checklist for drafting a new spec

- [ ] Create `my-product/main.yaml` using the [Matchday draft](tutorial/README.md#1-start-with-the-fan).
- [ ] Name the product, explain what it does and list the roles that use it.
- [ ] Pick one feature and state its goal.
- [ ] Write one flow showing how a role reaches that goal, step by step.
- [ ] Add a check for the result, such as “A second delivery of the same goal leaves the score at 2–1.”
- [ ] Run `cargo run --locked -- check my-product` from the repository root.

See the [format guide](FORMAT.md) when you need actions, shared types or platform screens.

## License

This project is available under the [MIT License](LICENSE).
