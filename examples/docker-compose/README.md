# Docker Compose

Read the [product](main.yaml) directly or open its [workspace](workspace.yaml). A command such as [`cli.up`](main.yaml#L3370) lists the checks that apply. Search for a check ID in `main.yaml` or `model.yaml` to read the rule and jump to the corresponding lines at the [pinned revision](https://github.com/docker/compose/tree/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5). The [shared model](model.yaml) holds types, action templates, state, sources and issue history.

## Decisions an operator can make

| Question | Where to look |
|---|---|
| Web treats database health as optional. What changes if a worker requires it? | [Shared startup conditions](main.yaml#L87) and [optional dependencies](main.yaml#L206) |
| Is a running container enough when it has no health check? | [Readiness](main.yaml#L1283) |
| Does a local image disappear from the printed build plan? | [Explicit builds](main.yaml#L825) and [build contexts](main.yaml#L766) |
| Can I still inspect a failed setup container after another `up`? | [Cleanup on retry](main.yaml#L1094) |
| Which replicas survive a scale change? | [Shrinking and growing](main.yaml#L1348) |
| Can I run a scheduled job before registering it? | [Job lifetime](main.yaml#L1620) |
| Does an archive go to the terminal, a pipe or a file? | [Copying files](main.yaml#L1833) and [exporting a filesystem](main.yaml#L1930) |
| If web and worker depend on API, what happens to them when I remove API? | [Named services and teardown order](main.yaml#L2637) |

## Shared command behavior

The [five-product run](../reconciliation/README.md) builds on the earlier pilot below. Open [`upCompatibility`](model.yaml#L182) to see the 15 inputs and nine option checks shared by `cli.up` and `validateUp`. In [prioritize-up-conflicts](main.yaml#L606), changing the timeout from −1 to zero reveals the next conflicting option. See `scale-without-recreation` for a case where the selected policy changes which replica is removed.

## Earlier Compose pilot

The [reconciler](../../crates/reconciler/README.md#docker-compose-pilot) examined eight goals with DeepSeek V4 Flash, xhigh reasoning and up to eight concurrent requests. Each draft saw the existing promises and production code across files. A second request tried to falsify it using additional callers and alternatives. Sixteen drafts received reviews. The reviewer kept twelve and revised four. A separate publication check withheld four overlong proposals, leaving twelve proposed checks.

The reviewed product adds **ten checks**. Review combined two versions of the readiness rule, narrowed existing rules on hook cleanup and migration completion, and recovered the useful part of a rejected job-lifetime proposal. Commands link to the checks in their owning flows. No new product concepts were needed.

One misleading draft claimed that a local image suppresses `build --print`. The [explicit build](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/pkg/compose/build.go#L38-L53) and [startup](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/pkg/compose/build.go#L82-L87) supply different information to the builder. That distinction explains why a local image can avoid a startup rebuild and still appear in a Bake plan.

| Measure at the same revision | Earlier condensed trace | Previous reviewed product | Pilot result |
|---|---:|---:|---:|
| YAML bytes | 2,621,251 | 170,899 | 181,104 |
| Flows | 2,068 | 89 | 89 |
| Checks including action templates | 5,155 | 148 | 158 |
| Production lines linked out of 31,076 | 29,515 | 1,302 | 1,514 |

The two reviewed sizes sum `main.yaml` and `model.yaml`. Both contain 13 features and 117 actions. The [command inventory](coverage.tsv) includes 47 commands and 311 input positions. Forty commands have behavioral checks. Seven have signatures only. The raw proposal run linked 1,425 lines. The pilot’s 4.87% fell below the 95% target. This percentage measures the union of pinned production ranges after excluding tests, blank lines and comment-only lines. It cannot establish how much of the product's behavior the spec describes.

## Checks against Compose

The [34 additional scenarios](../../crates/reconciler/tests/compose) exercise the pinned planner, build selection and operations with simulated engine responses. For example, the teardown tests start with a database, an API, two clients and an unrelated cache. They check exactly which services are targeted and whether the database can stop before every API replica has been removed. The Go overlay leaves the checkout untouched. These tests do not start a live Docker daemon.

Run from the repository root. The first two commands build the tools and check the YAML. Coverage and the Go tests need the [pinned Compose checkout](../ANALYSIS.md#reviewing-the-evidence-locally) at `data/checkouts/docker-compose`. The overlay script also needs Bash, Python 3, a Go toolchain compatible with the checkout’s `go.mod` and access to its module dependencies.

```sh
cargo build --locked --release -p spec -p spec-reconciler
target/release/spec check examples/docker-compose/workspace.yaml --product docker-compose
target/release/spec-reconciler coverage examples/docker-compose/workspace.yaml \
  --project docker-compose --revision 7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5
bash crates/reconciler/tests/compose/run.sh
```
