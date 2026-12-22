# Phases 1–3 across five open-source products

This historical comparison covers the five source-backed products at revisions `7cdcd65` and `e439faf`. Counts and observations through the verification section refer to those snapshots. Links to products and inventories open their maintained versions. See the [catalog](README.md) for current counts, [expansion instructions](#expand-the-current-examples) for the current CLI and [reconciliation report](reconciliation/README.md) for later changes.

**Keep all three extensions optional.** An explicit value passed between calls caught three mistakes the original blueprints could express only in prose. Naming the expected outcome made the same action useful for success and rejection. Naming the affected key resolved cases where a single command touches different records.

The clearest tradeoff appeared when we supplied every argument. The five reviewed studies have 167 links from a previous result. The fully expanded versions still have 167. Supplying the remaining arguments took 98 more types and 243 bindings. Those additions identify what a caller must provide. They supply no new evidence that one call produces a value used by another.

Read [the grammar guide](../FORMAT.md#typed-calls), [the original review](ANALYSIS.md), [the complete measurements](comparison/counts.csv), [the mutation results](comparison/experiments.csv) or [the observed literal results](comparison/literals.txt).

## Which files to read

| Layer | Contents | What the count means |
|---|---|---|
| [Before](ANALYSIS.md) | The five source-backed studies immediately before the grammar change | 439 flows, 388 actions, 473 checks |
| Reviewed | Each product’s `main.yaml` and `model.yaml` at `e439faf` | 524 authored flows, including 64 separate cases for existing errors and 21 further workflows |
| Indexed | Each product’s `coverage.tsv` at `e439faf` | One row per inventoried symbol with group, argument names and any related check IDs |
| Expanded | `build/expanded/<product>/{main.yaml,model.yaml,interfaces.tsv}`, built by [expand.py](../tools/expand.py) | The reviewed workflows plus 3,535 generated flows and their actions, with all argument slots bound |

The baseline comes from the last source review, which had already expanded the 53-flow first draft. Every original flow ID, action ID and check survived. The original 473 check declarations still have the same contents. The 30 issue discussions remain linked to the relevant flows. This pass adds two pull request histories and twenty source entries.

## What changed in the reviewed packages

| Product | Flows before → after | Actions before → after | Checks before → after | Exports | Bound arguments | From earlier results | Expectations | Targeted changes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| [Docker Compose](docker-compose/main.yaml) | 72 → 84 | 65 → 69 | 78 → 86 | 76 | 239 | 9 | 72 | 7 |
| [Redis](redis/main.yaml) | 91 → 109 | 84 → 88 | 101 → 107 | 92 | 390 | 13 | 107 | 16 |
| [pandas](pandas/main.yaml) | 91 → 116 | 78 → 83 | 104 → 108 | 91 | 449 | 48 | 105 | 2 |
| [Kubernetes](kubernetes/main.yaml) | 95 → 107 | 83 → 86 | 96 → 101 | 94 | 379 | 64 | 92 | 23 |
| [GitHub Actions runner](github-actions-runner/main.yaml) | 90 → 108 | 78 → 83 | 94 → 99 | 93 | 272 | 33 | 84 | 23 |
| **Five studies** | **439 → 524** | **388 → 409** | **473 → 501** | **446** | **1,729** | **167** | **460** | **71** |

The packages grew from 61 to 66 features, 192 to 210 named types, 660 to 680 sources and 921 to 1,027 steps. The reviewed blueprints use 184 queries and 225 commands. The 960 calls comprise 548 action invocations and 412 flow invocations. The other 67 steps describe work in words.

### Phase 1. Typed arguments and exports

There are 517 flows with inputs and 446 exported results. Of the 960 calls, 21 take no parameters, 816 bind every parameter, 69 bind a subset and 54 leave all arguments open. There are 91 explicit field or array selections. Passing an entire table only requires a reference to its producer.

Follow `report-orders` in [pandas](pandas/main.yaml). The table shapes are declared once in its [model](pandas/model.yaml). The parent refers to child flow results by local step ID. It can never reach through a child to one of its private steps.

| Step | Input from another call | Exported type |
|---|---|---|
| `load` | The caller supplies CSV text and column names | `RawOrder[]` |
| `dates` | `load` | `Order[]` |
| `deduplicate` | `dates` | `Order[]` |
| `enrich` | `deduplicate` plus customer records and validation mode | `JoinedOrder[]` |
| `count` | `enrich` plus the missing-region policy | `RegionCounts[]` |
| `sort` | `count` | `RegionCounts[]` |
| `export` | `sort` | `Text` |

**Limit.** A type match establishes a possible connection. It cannot prove that two `Name` values identify the same service or that a particular array contains an element. In `handoff-idle-work` the first claimed message supplies `/messages/0/id`. The scenario explicitly assumes that the first page transferred the entry. Redis can also return an empty batch and a continuation cursor. The pointer alone would be insufficient.

### Phase 2. Outcomes at one call

The 460 expectations select 347 effective checks, 70 declared error codes, 41 literal values and two successful completions. Every error on a reviewed action has an explicit call site. The compiler checks membership and literal shape. The [probe results](comparison/literals.txt) record the 41 literals at this revision. They keep `false`, `0`, `null`, `[null]` and `[]` distinct.

A repeated `XACK` returns 1 and then 0 for the same pending ID. In the runner, `parseAssignments` can reject an unterminated delimiter or a malformed line. Each failure has its own precondition and references the existing error declaration. No action or check has to be copied.

**Limit.** Choosing a check does not establish its truth. In the study, calling a flow exposed its declared checks and exported result. Version 0.1.1 also lets a flow declare the errors callers can select through `use`. [Call outcomes](../FORMAT.md#2-select-an-outcome-per-call)

### Phase 3. Keyed changes and input-driven effects

The five packages retain 81 literal transitions and add 11 changes driven by input values. Six assign a field, two increment, one decrements and two add or remove a member. Of 92 changes, 71 identify the affected record, including 21 compound keys.

- [Redis](redis/model.yaml) identifies a delivery by stream, group and ID. A payload has only stream and ID. Moving a set member affects both the source and destination. Subtracting a balance references a signed input and leaves overflow handling to the check.
- [Kubernetes](kubernetes/model.yaml) can select a Pod by `pod/namespace` and `pod/name` from one structured input. A storage expansion assigns the requested quantity. The observed capacity follows a separate read.
- [pandas](pandas/model.yaml) uses an owner handle and column label to identify the affected column. The same replacement value may reach many cells. The mask, row selection and copy semantics still matter.

**Limit.** Identity can be created by the command itself, as with delivery of a newly selected stream entry. A service selector can also affect several containers. For these cases the study leaves the target open. A named target alone cannot verify atomicity, cardinality, overflow, ordering or the direction of a Boolean transition.

## The full interface pass

The unit of coverage is the row in each linked inventory. The runner adds 161 public interface methods to the 24 identifiers measured previously. The other four inventories retain their original denominators. The five inventories therefore contain 3,374 earlier entries plus 161 newly enumerated methods.

| Inventory | Entries | With reviewed check links | Expanded flows | Expanded actions | Types | Supplied argument slots |
|---|---:|---:|---:|---:|---:|---:|
| [Compose CLI reference](docker-compose/coverage.tsv) | 47 | 39 | 131 | 116 | 67 | 630 |
| [Redis command definitions](redis/coverage.tsv) | 480 | 105 | 589 | 568 | 685 | 1,363 |
| [pandas reference names](pandas/coverage.tsv) | 1,648 | 73 | 1,764 | 1,731 | 670 | 5,687 |
| [Kubernetes OpenAPI operations](kubernetes/coverage.tsv) | 1,175 | 23 | 1,282 | 1,261 | 916 | 20,074 |
| [Runner registries and methods](github-actions-runner/coverage.tsv) | 185 | 26 | 293 | 268 | 140 | 743 |
| **Total** | **3,535** | **266** | **4,059** | **3,944** | **2,478** | **28,497** |

All 5,109 calls with inputs in the expanded packages bind every argument. A further 561 calls have no declared parameters. The 210 open arguments in the reviewed studies become caller inputs grouped by step, with 33 further bindings to pass those records through enclosing flows. The author can inspect every such assumption under `model.notes.callerSupplied`. The source of an externally supplied value remains open. A per-call reference to an earlier result always comes from a reviewed example.

An inventory link records a related check. One check can cover several commands and one command can participate in many workflows. A dash in the last column marks a surface without a reviewed check link. The 3,269 unlinked entries have generated contracts. They still need individual behavioral review. A controller decision, a library attribute and an HTTP endpoint measure different things.

The generator assigns a stable `api.` ID to each entry and records the exact name and source locator under `model.notes.interfaces`. It projects the public signature into typed calls. Optional flags, variadic arguments and defaults stay in source metadata. The expanded calls name all argument slots for a structural test. They do not prescribe submitting every option together. Query and command classifications for generated entries use conservative conventions from flags, HTTP operations, signatures and method names. Review those classifications before inferring side effects.

## What each checkout added

### Docker Compose

The [checked-in CLI descriptions](https://github.com/docker/compose/tree/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/docs/reference) include parent pages, aliases, Bridge and experimental commands. The inventory carries 245 local option declarations, including 227 visible ones, plus inherited options. The expanded contracts use the process exit code as the result. The reviewed flows distinguish a rendered project, a dependency decision and a running container.

In `audit-release-inputs` the caller supplies two structured hash scopes. The [CLI narrows the project](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/cmd/compose/config.go#L625-L669) before resolving service environment files. A missing environment file on an unrelated service did not block the selected hash. The [hash implementation](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/internal/confighash/hash.go#L162-L195) removes replica counts and retains the deploy object. Changing an existing count from one to three preserved the digest. Adding the deploy mapping where none existed changed it. This is why `scale-hash` has a precondition.

The image inventory also includes job and service volume images. A provider with no image or build contributes no synthesized service image. The [upstream cases](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/cmd/compose/config_test.go#L322-L432) and a CLI run agree on the four-image fixture. The model still has to explain the significance of an omitted mapping in prose.

### Redis

The [command files](https://github.com/redis/redis/tree/3265c9f52ca35a0a8c8198073be947fb81a01b2a/src/commands) span 18 groups. Of 480 definitions, 449 carry reply schemas. The other 31 keep an unconstrained result with an explicit metadata flag. Argument blocks, token alternatives, repetition, key specifications and flags survive expansion. Positional tuple schemas use Draft 2020-12 `prefixItems`. The recursive reference in `COMMAND DOCS` is rebased to its own reply type.

In `retain-until-acked` the first group receives `[2]`, the second receives `[1]` and the final history read is empty. In `ack-deleted-payload` both groups can still release their own pending references after deletion. A pending record and a stream payload demand different keys.

[Redis PR 15699](https://github.com/redis/redis/pull/15699) led to a second distinction in `grow-on-overflow`. For a one-bit field, assigning two with failure on overflow returned `[null]` at offsets 63 and 0. The first operation extended an empty string to eight bytes and increased the change counter once. The second left both length and counter unchanged. The [regression test](https://github.com/redis/redis/blob/3265c9f52ca35a0a8c8198073be947fb81a01b2a/tests/unit/bitfield.tcl#L168-L181) captures both cases. A null element in a result array cannot stand in for command failure or absence of an effect.

### pandas

The 16 [reference sections](https://github.com/pandas-dev/pandas/tree/d83b825eb8320af0bc7a7ba65df299a89f34ff87/doc/source/reference) yield 1,278 callable entries, 203 properties and 167 other attributes. The build exposes 1,395 inspectable signatures including property getters. For 1,351 entries the tool located Python source and verified the file against the checkout. It preserves argument position, annotation, default and documented return where available. Opaque Python types carry their spelling in `x-signature`. That metadata does not validate an arbitrary Python object.

`compare-unknown-masks` combines `[true, false, null]` with a missing scalar. AND yields `[null, false, null]`, OR yields `[true, null, null]` and XOR yields three missing results. [pandas PR 68452](https://github.com/pandas-dev/pandas/pull/68452) and its [regression test](https://github.com/pandas-dev/pandas/blob/d83b825eb8320af0bc7a7ba65df299a89f34ff87/pandas/tests/arrays/boolean/test_logical.py#L259-L269) distinguish this valid three-valued logic from an incompatible datetime operand. The latter raises `TypeError` in both operand orders.

The shared table model is effective for typed pipelines. It cannot prove that two frames have identical labels, that a merge preserves cardinality or that a particular buffer is shared. For example, `validate-result` can return null on successful comparison and raise an assertion for a dtype mismatch. Those are separate invocation outcomes.

### Kubernetes

The pinned [OpenAPI document](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/api/openapi-spec/swagger.json) contributes 838 definitions and 1,175 operations across 588 paths. The generator merges path and operation parameters and retains group, version, kind, method, path, response codes and media types. The two log handlers that declare no successful response schema carry an open result. The HTTP 401 declarations add 25 group checks and 1,175 negative call sites. This accounts for much of the expanded size. They describe OpenAPI declarations. The probes did not exercise each authorization path.

A field literally named `$ref` in `JSONSchemaProps` exposed a compiler bug. The compiler now walks schema locations for references and leaves field names and literal examples intact. In `maintain-cache` the watch uses `/version` of the collected page, including a replacement snapshot after expiry. The grammar preserves the version’s nominal type. Its freshness remains a server decision.

In `admit-budget` the CPU pair comes from `/regular/0/cpu` in a defaulted Pod. `check-hugepage-bound` uses [the upstream Pod-level tests](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/plugin/pkg/admission/limitranger/admission_test.go#L1671-L1747). A four GiB hugepage limit satisfies a four GiB maximum, and eight GiB fails. The compiler can follow structured resource requests and recognize the failure code. The admission implementation must evaluate the quantities.

### GitHub Actions runner

The inventory includes four listener commands, five file commands and fifteen workflow commands. The [Roslyn visitor](../tools/runner-interfaces/Program.cs) also collected 161 methods declared on public interfaces in `Runner.Listener` and `Runner.Worker`. It records method owners, overloads, parameters, modifiers, generic declarations, return types and file positions. Concrete implementations, private methods, hosted scheduling and third-party actions have different boundaries.

In `ephemeral-job` the accepted assignment supplies the worker request and job ID. The listener session supplies the close operation. The cleanup step refers to the installation. Reversing the steps now produces a forward reference. The blueprint still allows a change in the ordering of independent steps.

`reuse-checkout` passes the recovered tracking record into output cleanup, then selects the first tracked repository to designate the workspace. The [directory manager](https://github.com/actions/runner/blob/55f52e57985ab40b2bce0e5747564787525abaae/src/Runner.Worker/PipelineDirectoryManager.cs#L65-L119) distinguishes clearing untracked outputs, recreating tracked sources and resetting the entire pipeline. The [workspace tests](https://github.com/actions/runner/blob/55f52e57985ab40b2bce0e5747564787525abaae/src/Test/L0/Worker/PipelineDirectoryManagerL0.cs#L24-L183) exercise these scopes. A single `remove` operation would lose the distinction between an immediate child directory, its descendants and an explicitly tracked checkout.

## What the compiler caught

The [comparison script](../tools/compare.py) checks five unchanged controls and 16 edits to disposable copies in three configurations. Every control passed. See the [individual results](comparison/experiments.csv).

| Compiler | Product definitions | Edits rejected | Edits accepted |
|---|---|---:|---:|
| Baseline | Baseline | 8 | 8 |
| Phases 1–3 | Baseline | 8 | 8 |
| Phases 1–3 | Revised | 11 | 5 |

The three new rejections depend on declared data connections. Changing `parseOrderDates` to return a flag breaks the call to deduplication. Changing its input to text breaks the typed binding from the flow. Reversing the runner’s single-use assignment makes a step consume a result before it exists.

| Accepted change to a revised product | Why it passes |
|---|---|
| Reverse the Boolean direction of a Redis acknowledgment | The before and after types remain legal. |
| Rewrite the duplicate acknowledgment rule to claim a second success | The check ID and evidence link remain valid. |
| Change the delegating role on a composed Compose flow | The named role exists. Child actions retain their own permissions. |
| Move migration ahead of the database health decision | The migration has no typed dependency on the health result. |
| Replace the retry explanation with an immediate-retry promise | The compiler cannot infer a contradiction between prose and a numeric example. |

## Verification

| Scope | Results |
|---|---|
| Rust workspace | 49 passed, including the headless browser test. Formatting, Clippy with warnings denied, generated grammar checks and Git whitespace checks passed. |
| Docker Compose | 1,745 passing Go tests and subtests in the initial selection and 655 in the internal packages, 2,336 distinct passing package/test names after removing overlap. Six skips in the internal run. CLI probes used an absent daemon socket. |
| Redis | 3,378 passed, 17 ignored in 26 selected Tcl suites. Isolated server probes ran on a private Unix socket. |
| pandas | 64,027 passed, 4,007 skipped and 203 expected failures in the first run. Arrays, extensions, arithmetic, tools and strings added 64,258 passes, 7,910 skips and 321 expected failures. |
| Kubernetes | 8,487 initial passes and one skip, 2,526 additional admission, registry, validation and controller passes, and 323 integration passes against an isolated etcd process built from vendored sources. The API server, Jobs and CronJobs ran locally. |
| GitHub Actions runner | 1,165 passed, zero skipped in the .NET test assembly. The runner was never registered with a hosted service. |

The counts refer to selected upstream tests and include named subtests. They do not measure product coverage. None of these suites establishes the truth of all 501 checks. Live Docker stack execution was unavailable because the daemon socket denied access. Compose exit and dependency probes used the actual upstream logic with mocked Engine events. Kubernetes integration ran locally without a deployed cluster or external drivers.

The [literal comparison](comparison/literals.txt) is a separate experiment. It matched 29 Redis results, four pandas results, five Compose results and three Kubernetes results. The runner study uses check and error selectors. Go probes run as test overlays and leave the upstream trees clean. The Python and Go fixtures supply inputs outside the product document. The harness looks up each expected value by flow and step and rejects missing or extra observations.

## Reproduce the study

Use the current compiler for expansion and implementation probes. The [historical comparison](#compare-the-historical-snapshots) uses its own frozen compilers and inputs.

### Expand the current examples

Run from the repository root. The [regular tests](../README.md#development-checks) need no upstream checkouts. To generate interfaces, use the [pinned checkout instructions](ANALYSIS.md#reviewing-the-evidence-locally) and keep the working trees clean. Use Python 3.10 or later with PyYAML. For a small run, only the Redis checkout is needed.

```sh
cargo build --locked
python3 tools/expand.py --out build/redis-only redis
target/debug/spec check build/redis-only/redis
```

For all five products, also install the .NET 8 SDK and build pandas from the pinned revision in a separate Python environment. Use a build outside the clean checkout. Set `PANDAS_PYTHON` to the interpreter that has **both the pinned pandas build and Jinja2**. The generator checks the Git revisions, compares the tracked argument indexes and verifies source hashes for the Python definitions it can locate.

```sh
"$PANDAS_PYTHON" -c 'import pandas, jinja2'
python3 tools/expand.py --pandas-python "$PANDAS_PYTHON"
target/debug/spec check build/expanded
```

Each generated package contains the reviewed features plus one feature per interface group. The generator writes under `build/` by default. Use `--refresh` only when deliberately updating the tracked inventories. Review the check links individually.

### Reuse action templates in the expanded packages

With the same prerequisites, generate one workspace with shared signatures.

```sh
python3 tools/expand.py --action-templates --pandas-python "$PANDAS_PYTHON" --out build/full
target/debug/spec check build/full/workspace.yaml
python3 -m unittest tools.test_expansion
```

The generator follows inherited inputs when binding calls. It checks that factoring preserves the signatures. With `--action-templates`, Compose reuses the existing 47 CLI actions and the `choose-command` flow. The other products gain typed interface flows. The [current report](reconciliation/README.md#expand-the-typed-interfaces) distinguishes related and effective checks.

### Check the current literal outcomes

Install the Python `redis` client alongside PyYAML. Use Go toolchains matching the upstream module files and the .NET 8 SDK. Set `REDIS_SERVER` and `COMPOSE_CLI` to local binaries built at the recorded commits and `RUNNER_WORKER` to the corresponding `Runner.Worker.dll` with its dependencies alongside it. Keep the same `PANDAS_PYTHON` as above.

```sh
python3 tools/probe_results.py --redis "$REDIS_SERVER" --compose "$COMPOSE_CLI" \
  --pandas-python "$PANDAS_PYTHON" --runner-worker "$RUNNER_WORKER"
```

The harness starts a temporary Redis server, runs the pandas and Compose CLI cases, executes Go overlays and passes assignment files through the runner parser. It compares all 53 literal outcomes in the maintained packages. The historical [results file](comparison/literals.txt) records the earlier 41.

### Compare the historical snapshots

This optional experiment requires the two original snapshots and their matching compilers. Both predate [`idle-spec/0.1.1`](../FORMAT.md#format-version). The current compiler rejects those unversioned documents. In a source distribution without those revisions, read the [counts](comparison/counts.csv) and [edit results](comparison/experiments.csv) directly.

Set `BEFORE` to the directory containing revision `7cdcd65` and `AFTER` to the directory containing revision `e439faf`. Build the two historical compilers. To include the expanded rows in the counts, generate `build/expanded` with the generator, checkouts and configuration in the second snapshot. Run the following from the current repository root.

```sh
cargo build --locked --manifest-path "$BEFORE/Cargo.toml" --target-dir "$BEFORE/target"
cargo build --locked --manifest-path "$AFTER/Cargo.toml" --target-dir "$AFTER/target"
python3 tools/compare.py "$BEFORE/examples" "$BEFORE/target/debug/spec" \
  --after "$AFTER/examples" --current "$AFTER/target/debug/spec"
diff examples/comparison/experiments.csv build/comparison/experiments.csv
```

The script measures only the five products in the experiment. With all five historical expansions available, `diff examples/comparison/counts.csv build/comparison/counts.csv` should also produce no output.
