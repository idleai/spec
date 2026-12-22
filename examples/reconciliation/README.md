# Reconcile the five open-source examples

Open [the workspace](../open-source.yaml) or a product below. Read the conditions and outcomes in `main.yaml`. For the implementation of a rule, search its ID in the sibling `model.yaml` or use its direct `links`. Action templates hold shared rules and inputs. The product files are ready to read as checked in.

## Current behavior cases

The five products now have **544 flows, 459 actions and 652 checks** across 67 features. The 988 calls include 488 explicit outcomes and 46 literal input bindings. Commands describe 94 state changes. Conditions remain prose. The compiler checks the calls and their types, and [implementation probes](../../tools/probe_results.py) compare 53 literal results and exercise selected error paths.

| Product | Boundary to inspect |
|---|---|
| [Redis](../redis/main.yaml#L567) | On a persistent string, a zero timeout with `GT` returns 0 and keeps the key. With `LT` it returns 1 and deletes the key. Both calls check the resulting TTL. |
| [GitHub Actions runner](../github-actions-runner/main.yaml#L970) | Null and an unknown cleanup mode both select `preserve-workspace` on `prepareWorkspace`. |
| [pandas](../pandas/main.yaml#L994) | A many-to-one merge with duplicate right keys raises `MergeError`. Only the retry uses the corrected table for the join. |
| [Kubernetes](../kubernetes/main.yaml#L656) | Distinct `Namespace` and `Name` inputs prevent swapped deployment keys. A [scale poll](../kubernetes/main.yaml#L786) checks the requested, desired and reported counts. |
| [Docker Compose](../docker-compose/main.yaml#L592) | With default options, `validateUp` rejects a wait timeout of −1 and accepts zero. |

## Typed cases

The [typed run](decisions-v3/) started from 533 flows and 625 checks at revision `545269b`. It used an empty cache, the same pinned revisions and the same eight goals per product as the [check-only run](#earlier-check-only-run). DeepSeek V4 Flash ran with xhigh reasoning and up to eight concurrent requests. Each second pass used a fresh context. One Compose review hit the output limit and succeeded on retry. The archives contain 40 draft responses and 35 review responses.

Of 64 candidate rules, 57 passed the initial filters and all 57 received a review. The reconciler proposed 45 checks, including nine typed cases. The table separates these proposals from the changes in the primary examples. The last column counts the production lines linked by the edited products.

| Product and case | Reviewed rules | Proposed checks | Typed cases | Net new checks | Linked lines |
|---|---:|---:|---:|---:|---:|
| [Compose option order](../docker-compose/main.yaml#L606) | 14 | 11 | 2 | 7 | 1,877 |
| [Redis out-of-range balance](../redis/main.yaml#L1037) | 13 | 12 | 3 | 9 | 432 |
| [pandas repeated missing IDs](../pandas/main.yaml#L133) | 6 | 5 | 1 | 2 | 304 |
| [Kubernetes claim retention](../kubernetes/main.yaml#L1112) | 11 | 7 | 0 | 4 | 694 |
| [Runner multiline file parsing](../github-actions-runner/main.yaml#L2181) | 13 | 10 | 3 | 5 | 1,588 |
| **Total** | **57** | **45** | **9** | **27** | **4,895** |

The review folded 18 proposals into existing checks and corrected 12 before adoption. Each archive’s `reviewed_checks` maps proposal IDs to the checks that now express the behavior. All mapped checks have a source link and apply to an action. The update adds 11 flows and one query that determines when the runner evaluates `continue-on-error`.

One generated Compose case described a negative timeout but left it unbound and expected an attachment error. The pinned CLI rejected the timeout first. The reviewed flow now binds −1 and zero separately with identical conflicting flags. In Kubernetes, the timeout rule belongs to [waiting for scale](../kubernetes/main.yaml#L804), while claim adjustments precede scale-down. The compiler checks types, but runtime probes and source review are still needed to catch these distinctions.

## Earlier check-only run

The measurements below describe the original run and its edits before the input and outcome corrections above. Replay uses the original check-only strategy. New runs can also propose [typed cases](../../crates/reconciler/README.md#typed-cases).

The reconciler loaded all 529 starting flows and targeted eight goals per product for new inference. DeepSeek V4 Flash ran with xhigh reasoning and up to eight concurrent requests. The same model used a fresh context to challenge drafts against additional source ranges. The reviewed column counts drafts that received a second response. Proposed checks passed automatic filters. The edited products keep new conclusions marked `basis: proposed`.

| Product | Reviewed drafts | Proposed checks | Net new checks | Action templates | Inventory entries | Linked production lines after editing |
|---|---:|---:|---:|---:|---:|---:|
| [Docker Compose](../docker-compose/main.yaml) | 12/14 | 11 | 19 | 7 | 47 | 1,772 / 31,076 (5.70%) |
| [Redis](../redis/main.yaml) | 11/11 | 11 | 11 | 1 | 480 | 271 / 150,956 (0.18%) |
| [pandas](../pandas/main.yaml) | 9/9 | 6 | 4 | 2 | 1,648 | 241 / 276,251 (0.09%) |
| [Kubernetes](../kubernetes/main.yaml) | 10/10 | 6 | 6 | 2 | 1,175 | 599 / 605,334 (0.10%) |
| [GitHub Actions runner](../github-actions-runner/main.yaml) | 16/16 | 13 | 12 | 2 | 185 | 1,516 / 109,993 (1.38%) |

Of 60 drafts, 58 received model reviews and 47 became automatic proposals. The review for both Docker Compose `initial-sync` drafts ran out of tokens on three attempts. Neither draft passed the automatic review. Direct inspection of [watch setup and file selection](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/internal/devwatch/watch.go#L807-L870) and [transfer behavior](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/internal/sync/tar.go#L73-L115) informed the edited checks. Ten upstream watch and sync tests passed.

After this earlier review the products contained 67 features, 530 flows, 457 actions and 625 distinct checks, counting a shared check once. They retained every original flow and action and added 52 checks. Edits can combine proposals, tighten existing checks, or add a rule from direct source review. The net change compares the result with the starting products at revision `36cd3db`. It includes the earlier Compose study's option checks.

At the start of that run, `main.yaml` and `model.yaml` totaled 790,238 bytes. The reviewed products used 850,955 bytes, including their source links. Expanding the typed inventory brought the same files to 11,168,081 bytes. The response archives, indexes and reports stay outside these totals.

The line count is the union of pinned production ranges, excluding blank lines, comment-only lines and tests. All five products are below the historical 95% line target. This experiment does not estimate what fraction of all behavior is correct or complete. In particular, a typed interface entry can have no behavioral check.

## Read a decision

- **Docker Compose** shares [`upCompatibility`](../docker-compose/model.yaml#L182) between option validation and `cli.up`. Follow [`scale-without-recreation`](../docker-compose/main.yaml#L1375) to predict which replica is removed.
- **Redis** separates the previous bit returned by SETBIT from the change in string length. See [`clear-past-end`](../redis/main.yaml#L1928).
- **pandas** explains which side of a join must be unique in [`merge-cardinality`](../pandas/main.yaml#L110). The `Validation` type lists both long names and aliases.
- **Kubernetes** separates waiting for the replica count from rollout progress. See [`wait-for-scale`](../kubernetes/main.yaml#L786) and [`inspect-rollout`](../kubernetes/main.yaml#L821).
- **GitHub Actions runner** distinguishes a timed-out step from a canceled job in [`step-timeout`](../github-actions-runner/main.yaml#L104). See [`background-before-cleanup`](../github-actions-runner/main.yaml#L1975) for the order of post steps.

## Reproduce the generated proposals

You can validate the current workspace without any historical data. To replay the proposals, use Python 3, Git, the [pinned upstream checkouts](../ANALYSIS.md#reviewing-the-evidence-locally) and the matching **pre-review inputs**. The current products already include the reviewed changes and cannot serve as replay inputs.

Run from the repository root.

```sh
cargo build --locked --release -p spec -p spec-reconciler
target/release/spec check examples/open-source.yaml
```

For a source archive or a clone without the original history, supply `--seeds` with the original workspace manifest or its directory. It must include the five product directories with their `main.yaml` and `model.yaml` files. For example, if the optional replay inputs are unpacked under `data/spec-replay-inputs/`, use these commands.

```sh
python3 tools/reconcile_examples.py --replay v3 --seeds data/spec-replay-inputs/v3/open-source.yaml
python3 tools/reconcile_examples.py --replay v2 --seeds data/spec-replay-inputs/v2/open-source.yaml
```

When the Git history contains the original inputs, omit `--seeds`. The [script](../../tools/reconcile_examples.py) reads just the workspace and its five products from the tree at `545269b` for v3 or `36cd3db` for v2. The script requires a fresh output directory for each replay. Use `--out` to choose a different directory on repeat runs.

Use a YAML 1.2 reader for the generated files. For example, `on` is a pandas parameter and `YES` is a Redis token. Some YAML 1.1 readers interpret both as booleans.

Both runs used unversioned inputs. For the original inputs or their `idle-spec/0.1` copies, replay updates the product and workspace headers and moves the original `contracts` declarations to `model.action_templates` in a temporary copy. It reads the current replay bundle directly. The archived seed and package hashes cover those [`idle-spec/0.1.1` documents](../../FORMAT.md#format-version). A separate digest checks the original model responses.

Each run’s five JSON files store the focused flow IDs, response contents and digests. They include rejected candidates. They contain no private endpoint settings or reasoning traces. Replay reads the seed files, parses the pinned Git objects, regenerates the proposals offline and checks the seed, response and package hashes. The reconciler then verifies the output, including the per-file ranges.

Read the typed proposals in `build/replay-v3/<product>/main.yaml` and the verdicts in the adjacent `report.json`. The original check-only replay writes to `build/replay/`. The shorter `--replay` still selects v2. To run another live pass against today's edited products, configure [inference](../../crates/reconciler/README.md#inference) and run `python3 tools/reconcile_examples.py --live`. Add `--project redis` to limit either mode. The script treats exit code 3 as a completed run below the line target.

## Expand the typed interfaces

Follow the [inventory setup](../PHASES.md#expand-the-current-examples) and [action template instructions](../PHASES.md#reuse-action-templates-in-the-expanded-packages) to generate `build/full/workspace.yaml`. All 3,535 entries are retained. The current expanded products have 4,032 flows and 3,947 actions. Compose reuses the 47 commands declared in the reviewed product. The inventory generator checks every factored signature against the original before writing it.

Each product’s generated `interfaces.tsv` shows the action ID and separates related checks (`reviewed_checks`) from effective checks (`action_checks`). Their intersection is `linked_checks_on_action`. Of 283 interfaces with related checks, 40 Compose actions carry a linked check. The remaining 243 links provide context only. Kubernetes also has generated HTTP 401 checks.

The `result_schema` column flags 1,490 `signature-only` results that retain only the language type spelling and 39 `unspecified` results with empty or descriptive schemas. The other 2,006 rows have a schema. A schema can constrain the shape of a reply without establishing what a call will return.
