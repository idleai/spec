# Reconcile the five open-source examples

Open [the workspace](../open-source.yaml) or a product below. Read the conditions and outcomes in `main.yaml`. For the implementation of a rule, search its ID in the sibling `model.yaml` or use its direct `links`. Contracts hold shared rules and inputs. The product files are ready to read as checked in.

## Current behavior cases

The five products now have **533 flows, 458 actions and 625 checks** across 67 features. All 52 checks added during the review apply to at least one action. The 970 calls include 470 explicit outcomes and 13 literal input bindings. Commands describe 94 state changes. Conditions remain prose. The compiler checks the calls and their types, and [implementation probes](../../tools/probe_results.py) check selected outcomes.

| Product | Boundary to inspect |
|---|---|
| [Redis](../redis/main.yaml#L534) | On a persistent string, a zero timeout with `GT` returns 0 and keeps the key. With `LT` it returns 1 and deletes the key. Both calls check the resulting TTL. |
| [GitHub Actions runner](../github-actions-runner/main.yaml#L943) | Null and an unknown cleanup mode both select `preserve-workspace` on `prepareWorkspace`. |
| [pandas](../pandas/main.yaml#L975) | A many-to-one merge with duplicate right keys raises `MergeError`. Only the retry uses the corrected table for the join. |
| [Kubernetes](../kubernetes/main.yaml#L663) | Distinct `Namespace` and `Name` inputs prevent swapped deployment keys. A [scale poll](../kubernetes/main.yaml#L793) checks the requested, desired and reported counts. |
| [Docker Compose](../docker-compose/main.yaml#L660) | With default options, `validateUp` rejects a wait timeout of −1 and accepts zero. |

## Archived PR #4 experiment

The measurements below describe the original run and its edits before the input and outcome corrections above. Replay uses the original check-only strategy. New runs can also propose [typed cases](../../crates/reconciler/README.md#typed-cases).

The reconciler loaded all 529 starting flows and targeted eight goals per product for new inference. DeepSeek V4 Flash ran with xhigh reasoning and up to eight concurrent requests. The same model used a fresh context to challenge drafts against additional source ranges. The reviewed column counts drafts that received a second response. Proposed checks passed automatic filters. The edited products keep new conclusions marked `basis: proposed`.

| Product | Reviewed drafts | Proposed checks | Net new checks | Shared contracts | Inventory entries | Linked production lines after editing |
|---|---:|---:|---:|---:|---:|---:|
| [Docker Compose](../docker-compose/main.yaml) | 12/14 | 11 | 19 | 7 | 47 | 1,772 / 31,076 (5.70%) |
| [Redis](../redis/main.yaml) | 11/11 | 11 | 11 | 1 | 480 | 271 / 150,956 (0.18%) |
| [pandas](../pandas/main.yaml) | 9/9 | 6 | 4 | 2 | 1,648 | 241 / 276,251 (0.09%) |
| [Kubernetes](../kubernetes/main.yaml) | 10/10 | 6 | 6 | 2 | 1,175 | 599 / 605,334 (0.10%) |
| [GitHub Actions runner](../github-actions-runner/main.yaml) | 16/16 | 13 | 12 | 2 | 185 | 1,516 / 109,993 (1.38%) |

Of 60 drafts, 58 received model reviews and 47 became automatic proposals. The review for both Docker Compose `initial-sync` drafts ran out of tokens on three attempts. Neither draft passed the automatic review. Direct inspection of [watch setup and file selection](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/internal/devwatch/watch.go#L807-L870) and [transfer behavior](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/internal/sync/tar.go#L73-L115) informed the edited checks. Ten upstream watch and sync tests passed.

The edited products contain 67 features, 530 flows, 457 actions and 625 distinct checks, counting a shared check once. They retain every original flow and action and add 52 checks. Edits can combine proposals, tighten existing checks, or add a rule from direct source review. The net change compares the result with the [starting products](https://github.com/idleai/spec/tree/36cd3db79acf6e70057269eeaeeecea4a67c0d0288ec19cc4761f5a613dedd16/examples). It includes the earlier Compose study's option checks.

The starting products total 790,238 bytes for `main.yaml` and `model.yaml`. The reviewed products use 850,955 bytes, including their source links. Expanding the typed inventory brings the same files to 11,168,081 bytes. The response archives, indexes and reports stay outside these totals.

The line count is the union of pinned production ranges, excluding blank lines, comment-only lines and tests. All five products are below the historical 95% line target. This experiment does not estimate what fraction of all behavior is correct or complete. In particular, a typed interface entry can have no behavioral check.

## Read a decision

- **Docker Compose** shares [`upCompatibility`](../docker-compose/main.yaml#L36) between option validation and `cli.up`. Follow [`scale-without-recreation`](../docker-compose/main.yaml#L1418) to predict which replica is removed.
- **Redis** separates the previous bit returned by SETBIT from the change in string length. See [`clear-past-end`](../redis/main.yaml#L1800).
- **pandas** explains which side of a join must be unique in [`merge-cardinality`](../pandas/main.yaml#L118). The `Validation` type lists both long names and aliases.
- **Kubernetes** separates waiting for the replica count from rollout progress. See [`wait-for-scale`](../kubernetes/main.yaml#L793) and [`inspect-rollout`](../kubernetes/main.yaml#L818).
- **GitHub Actions runner** distinguishes a timed-out step from a canceled job in [`step-timeout`](../github-actions-runner/main.yaml#L87). See [`background-before-cleanup`](../github-actions-runner/main.yaml#L1926) for the order of post steps.

## Reproduce the generated proposals

Use the [pinned checkouts](../../crates/reconciler/README.md#run-from-the-workspace-root) and a clone with the [input revision](https://github.com/idleai/spec/commit/36cd3db79acf6e70057269eeaeeecea4a67c0d0288ec19cc4761f5a613dedd16) in its history. Run from the repository root.

```sh
cargo build --locked --release -p spec -p spec-reconciler
target/release/spec check examples/open-source.yaml
python3 tools/reconcile_examples.py --replay
```

Use a YAML 1.2 reader for the generated files. For example, `on` is a pandas parameter and `YES` is a Redis token. Some YAML 1.1 readers interpret both as booleans.

The five JSON files here store the focused flow IDs, response contents and digests. They include rejected candidates. They contain no private endpoint settings or reasoning traces. Replay reads the original seed tree, parses the pinned Git objects, regenerates the proposals offline and checks the seed, response and package hashes. The reconciler then verifies the output, including the per-file ranges. For a shallow clone, supply `--seeds PATH` pointing to a copy of the original examples directory. Use a fresh `--out` directory when repeating a replay.

Read the original proposals in `build/replay/<product>/main.yaml` and the verdicts in `report.json`. Compare them with the edited examples above. To run another live pass against today's edited products, configure [inference](../../crates/reconciler/README.md#inference) and run `python3 tools/reconcile_examples.py --live`. Add `--project redis` to limit either mode. The script treats exit code 3 as a completed run below the line target.

## Expand the typed interfaces

Follow the [inventory instructions](../PHASES.md#reuse-shared-contracts-in-the-expanded-packages) to generate `build/full/workspace.yaml`. All 3,535 entries are retained. The current expanded products have 4,021 flows and 3,946 actions. Compose reuses the 47 commands declared in the reviewed product. The inventory generator checks every factored signature against the original before writing it.

Each product’s generated `interfaces.tsv` shows the action ID and separates related checks (`reviewed_checks`) from effective checks (`action_checks`). Their intersection is `linked_checks_on_action`. Of 283 interfaces with related checks, 40 Compose actions carry a linked check. The remaining 243 links provide context only. Kubernetes also has generated HTTP 401 checks.

The `result_schema` column flags 1,490 `signature-only` results that retain only the language type spelling and 39 `unspecified` results with empty or descriptive schemas. The other 2,006 rows have a schema. A schema can constrain the shape of a reply without establishing what a call will return.
