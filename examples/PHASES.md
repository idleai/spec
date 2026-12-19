# Phases 1–3 across five open-source products

This study records the [original Phase 1–3 results](https://github.com/idleai/spec/tree/e439fafb13809d6e9db58fffc74740f2364096863227e06b8eb9a6a71f9dd3ee/examples). The [five-product reconciliation report](reconciliation/README.md) gives the current counts, explains shared contracts and shows how to replay the proposals.

**Keep all three extensions optional.** An explicit value passed between calls caught five mistakes the original blueprints could express only in prose. Naming the expected outcome made the same action useful for success and rejection. Naming the affected key resolved cases where a single command touches different records.

The clearest tradeoff appeared when we supplied every argument. The five reviewed studies have 167 links from a previous result. The fully expanded versions still have 167. Supplying the remaining arguments took 98 more types and 243 bindings. Those additions identify what a caller must provide. They supply no new evidence that one call produces a value used by another.

Read [the grammar guide](../FORMAT.md#typed-calls), [the original review](ANALYSIS.md), [the complete measurements](comparison/counts.csv), [the mutation results](comparison/experiments.csv) or [the observed literal results](comparison/literals.txt).

## Which files to read

| Layer | Contents | What the count means |
|---|---|---|
| [Before](https://github.com/idleai/spec/tree/7cdcd6520adba70fb7ee83ca16cad2094a43f6ee9aea0a44310e5db35c842024/examples) | The five source-backed studies immediately before the grammar change | 439 flows, 388 actions, 473 checks |
| Reviewed | Each product’s `main.yaml` and `model.yaml` in this directory | 524 authored flows, including 64 separate cases for existing errors and 21 further workflows |
| Indexed | Each product’s `coverage.tsv` | One row per inventoried symbol with group, argument names and any related check IDs |
| Expanded | `build/expanded/<product>/{main.yaml,model.yaml,interfaces.tsv}`, built by [expand.py](../tools/expand.py) | The reviewed workflows plus 3,535 generated flows and their actions, with all argument slots bound |

The baseline comes from the last source review, which had already expanded the 53-flow first draft. Every original flow ID, action ID and check survived. The original 473 check declarations still have the same contents. The 30 issue discussions remain linked to the relevant flows. This pass adds two pull request histories and twenty source entries. The ten visual packages compile as well, with new call annotations in three.

## What changed in the reviewed packages

| Product | Flows before → now | Actions before → now | Checks before → now | Exports | Bound arguments | From earlier results | Expectations | Targeted changes |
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

The same structure works for [Eventbrite](eventbrite/main.yaml). `issueOrder` returns an order. The retrieval call consumes `/id` from that order. The buyer exports a ticket, the door staff consume its ID and the repeated scan uses the ID from the first scan. [Wise](wise/main.yaml) reads the current transfer and passes its ID to cancellation. The screen binding and role checks remain independent of these links.

**Limit.** A type match establishes a possible connection. It cannot prove that two `Name` values identify the same service or that a particular array contains an element. In `handoff-idle-work` the first claimed message supplies `/messages/0/id`. The scenario explicitly assumes that the first page transferred the entry. Redis can also return an empty batch and a continuation cursor. The pointer alone would be insufficient.

### Phase 2. Outcomes at one call

The 460 expectations select 347 effective checks, 70 declared error codes, 41 literal values and two successful completions. Every error on a reviewed action has an explicit call site. The compiler checks membership and literal shape. The [separate probes](../tools/probe_results.py) compare actual values to the 41 literals. They keep `false`, `0`, `null`, `[null]` and `[]` distinct.

A repeated `XACK` returns 1 and then 0 for the same pending ID. A repeated Eventbrite scan selects `already_used`. In the runner, `parseAssignments` can reject an unterminated delimiter or a malformed line. Each failure has its own precondition and references the existing error declaration. No action or check has to be copied.

**Limit.** Choosing a check does not establish its truth. Calling a flow exposes its declared checks and exported result. The caller cannot select a private action error through `use`. A child that needs an explicit failure contract currently requires a separate flow or a direct action call.

### Phase 3. Keyed changes and input-driven effects

The five packages retain 81 literal transitions and add 11 changes driven by input values. Six assign a field, two increment, one decrements and two add or remove a member. Of 92 changes, 71 identify the affected record, including 21 compound keys.

- [Redis](redis/model.yaml) identifies a delivery by stream, group and ID. A payload has only stream and ID. Moving a set member affects both the source and destination. Subtracting a balance references a signed input and leaves overflow handling to the check.
- [Kubernetes](kubernetes/model.yaml) can select a Pod by `pod/namespace` and `pod/name` from one structured input. A storage expansion assigns the requested quantity. The observed capacity follows a separate read.
- [pandas](pandas/model.yaml) uses an owner handle and column label to identify the affected column. The same replacement value may reach many cells. The mask, row selection and copy semantics still matter.
- [Duolingo](duolingo/main.yaml) uses `increment: {input: xpAward}` on the learner’s progress. [Wise](wise/main.yaml) can target a transfer on both the paid and insufficient-balance branches.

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

The [comparison script](../tools/compare.py) runs seven unchanged controls and the same 29 edits on disposable copies in three configurations. Every control passed. The unmodified 15 original packages also compiled with both binaries and printed identical summaries.

| Compiler | Product definitions | Edits rejected | Edits accepted |
|---|---|---:|---:|
| Baseline | Baseline | 16 | 13 |
| Phases 1–3 | Baseline | 16 | 13 |
| Phases 1–3 | Revised | 21 | 8 |

All five new rejections come from declared data dependencies. Changing `issueOrder` to return an ID breaks the retrieval pointer. Changing `parseOrderDates` to return a flag breaks the call to deduplication. Changing its input to text breaks the typed binding from the flow. Checking a ticket before buying it and reversing the runner’s single-use assignment both consume unavailable results.

The eight remaining accepted edits illustrate the limits.

| Accepted change | Cases | Why it passes |
|---|---:|---|
| Reverse the Boolean direction of admission or acknowledgment | 2 | The before and after types remain legal. |
| Rewrite a duplicate-attempt rule to claim a second success | 2 | The check ID and evidence link remain valid. |
| Change the delegating role on a composed flow | 2 | The named role exists. Child actions retain their own permissions. |
| Move migration ahead of the database health decision | 1 | The migration has no typed dependency on the health result. |
| Replace the retry explanation with an immediate-retry promise | 1 | A compiler cannot infer a contradiction between prose and a numeric example. |

The eight cases should guide further design. A contributor can verify a permanent product rule through a check, a condition and a separate test. The product document stores no record of a particular execution. This change introduces no clock, scheduler, run history, deadline operator or Phase 4 syntax.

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

Run these commands from the repository root. The regular compiler and tests require no upstream checkouts.

```sh
cargo build --locked
cargo test --locked --workspace
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
target/debug/spec check examples
```

To generate the complete interface packages, follow the [pinned checkout instructions](ANALYSIS.md#reviewing-the-evidence-locally). Keep clean clones under `data/checkouts/`. Use Python 3.10 or newer with PyYAML, the .NET 8 SDK and a separate Python environment containing pandas built from the pinned checkout with Jinja2 available. Set `PANDAS_PYTHON` to that interpreter. The extractor verifies the five Git revisions, tracked argument indexes and source hashes for Python definitions it can locate. It rejects an unresolved reference name.

```sh
python tools/expand.py --pandas-python "$PANDAS_PYTHON"
target/debug/spec check build/expanded
```

For a single study, append its directory name, for example `redis`. Each generated package contains its complete human-authored feature set and an additional feature per interface group. The generator writes only to `build/` by default. Use `--refresh` to regenerate tracked inventory rows after a deliberate source update. Review the check links individually. Repeated generation in this environment produced byte-identical YAML and indexes across all five products.

### Reuse shared contracts in the expanded packages

To generate a single workspace for the five products with shared action signatures, use the same checkouts and Python environment.

```sh
python tools/expand.py --contracts --pandas-python "$PANDAS_PYTHON" --out build/full
target/debug/spec check build/full/workspace.yaml
python -m unittest tools.test_expansion
```

The generator follows inherited inputs when binding calls. It only factors fields with identical types and values, and expands every changed signature to compare it with the original. Compose already declares its CLI actions. Its inventory points to those actions and the `choose-command` flow. The other profiles generate typed interface flows. Interface signatures and behavioral checks have separate counts.

For the literal comparison, install the Python Redis client in the environment running the script. Use the pinned Go toolchains and set `REDIS_SERVER` and `COMPOSE_CLI` to local binaries built at the recorded commits. Set `RUNNER_WORKER` to the pinned Runner build’s `Runner.Worker.dll` with its dependencies alongside it. The harness starts a temporary Redis server, runs the pandas and Compose CLI cases, executes Go overlays, and passes the literal assignment files through the Runner parser.

```sh
python tools/probe_results.py --redis "$REDIS_SERVER" --compose "$COMPOSE_CLI" \
  --pandas-python "$PANDAS_PYTHON" --runner-worker "$RUNNER_WORKER"
```

To reproduce the historical before/after numbers, run the comparison in a checkout of the [original study](https://github.com/idleai/spec/tree/e439fafb13809d6e9db58fffc74740f2364096863227e06b8eb9a6a71f9dd3ee). Both sets of inputs use the unversioned grammar from that time. The current compiler requires [`idle-spec/0.1`](../FORMAT.md#format-version). The comparison writes `counts.csv` and `experiments.csv` under `build/comparison/`. Generate `build/expanded` in the study checkout first to include that third layer in the counts.

```sh
baseline=$(git log -1 --format=%H --fixed-strings --grep='Record five source-backed product specs')
test -n "$baseline"
mkdir -p build/before
git archive "$baseline" | tar -x -C build/before
cargo build --locked --manifest-path build/before/Cargo.toml --target-dir build/before-target
python tools/compare.py build/before/examples build/before-target/debug/spec
diff examples/comparison/counts.csv build/comparison/counts.csv
diff examples/comparison/experiments.csv build/comparison/experiments.csv
```

## Recommendation

Keep the reviewed YAML as the day-to-day specification. Generate the complete inventories to audit omissions and stress the type system. Prefer a named record, one exported result and a short pointer for complex data. Use an explicit error when the caller must distinguish rejection from a successful empty result. Add a key when the change applies to one identifiable record.

The next useful design question is how to qualify a selection from a collection. Redis may return an empty claim page, Kubernetes can select several replicas, and a pandas mask can update many rows. A scalar target cannot explain those cardinalities. Test these cases against the visual examples before extending the grammar again.
