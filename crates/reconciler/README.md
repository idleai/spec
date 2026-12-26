# spec-reconciler

Extend a reviewed product package with candidate checks from a pinned implementation. All five profiles synthesize product behavior by default. A source link measures traceability. A linked range can contain logic no check describes.

The [five-product review](../../examples/reconciliation/README.md) includes frozen responses and a replay command. You can inspect the edited products directly in the [workspace](../../examples/open-source.yaml).

## Before you start

Use Rust 1.89 or later, Cargo and a C toolchain for the parsers. Run `cargo build --locked --release -p spec-reconciler` from the repository root. The [size comparison](#yaml-compactness) and [behavior assessment](#assess-externally-observable-behavior) work with local product files alone.

For source analysis, prepare a [pinned checkout](../../examples/ANALYSIS.md#reviewing-the-evidence-locally) for each selected project. For an offline first run, try [counting source links](../../examples/docker-compose/README.md#checks-against-compose) with just the Compose checkout.

The pilot and full synthesis commands below use [inference](#inference) unless you add `--offline`. Both generation and verification can exit with status 3 for a valid package below the requested coverage target. Run verification even in that case.

## Docker Compose pilot

Start with the [reviewed product](../../examples/docker-compose/main.yaml) or its [workspace](../../examples/docker-compose/workspace.yaml). The reconciler reads the product and writes a self-contained copy, including its model, under the output directory. The original workspace and model files stay in place. This command uses the pilot’s goals with the current seed and strategy.

```sh
cargo build --locked --release -p spec-reconciler
target/release/spec-reconciler --project docker-compose --out build/compose-trial \
  --target 95 --jobs 8 --reasoning-effort xhigh --max-requests 16 \
  --focus run-startup-hooks --focus wait-for-startup --focus run-named-job \
  --focus collect-files --focus build-target --focus teardown-in-order \
  --focus resize-service --focus bring-up-stack
target/release/spec-reconciler --project docker-compose --out build/compose-trial --verify
```

### How a check earns a place

1. **Choose a user goal.** For each unlocked flow, [find its pinned code](src/synthesis/context.rs) and related declarations. The prompt includes conditions and outcomes in the feature. It follows `extends` and `with` to find shared checks and their ranges, and tells the model which actions inherit each rule. With no `--focus`, the search visits well-linked goals across features before revisiting the same feature.
2. **[Draft a rule](src/synthesis/draft.txt).** Ask [what changes](src/synthesis/decisions.txt) when a user varies an input. The model can abstain or propose up to two conditional checks. A genuinely different goal can become a sibling flow under the same feature with an existing role.
3. **[Try to break it](src/synthesis/challenge.txt).** A second request sees the frozen proposals. Search again from the cited declarations, including callers up to two hops away, and add up to 16 previously unseen excerpts. For example, the explicit build command and startup supply different information about local images. The reviewer must challenge the rule and predict a distinct scenario to keep or revise it. Missing, ambiguous or rejected reviews cannot publish a rule.
4. **[Validate and publish](src/synthesis/publish.rs).** Require 2–5 short citations across at least two declarations. Derive paths from the supplied excerpts and enforce a 12-line limit per range. Each final condition and outcome must fit 240 bytes. Generated checks keep `basis: proposed`. Human notes never enter the prompts. Locked subtrees stay intact.

The first request and the review both count toward `--max-requests`. A cold run with a budget of 16 can study eight flows. Cache hits cost no requests. An empty offline cache leaves the seed intact. `--verify` replays the archived responses against the matching seed and pinned commit. Exit status 3 means the package is valid and line coverage is below target. This mode ignores `--implementation-details` and `--rounds`. There is no fallback that turns statements into checks.

Read the YAML directly. For auditing, `report.json` records the goals, indexed source ranges, verdicts and reasons for withholding reviewed drafts. Under `review_overlaps`, two new checks in different flows are flagged when they share at least two thirds of the smaller set of cited production lines. Inspect these pairs before merging. The same code can support different decisions. `proposals.json` preserves responses including rejected candidates. Neither file is part of the product.

The reviewer uses the same model with a fresh context. Retrieval relies on names and call patterns and can miss a caller. A valid link establishes location only. Run the [Compose scenarios](tests/compose) against the pinned checkout from the workspace root with `bash crates/reconciler/tests/compose/run.sh`. They use a Go test overlay and fake engine responses. No files are added to the checkout.

### Typed cases

The default strategy, `decisions-v3`, lets a draft include one [typed case](src/synthesis/typed.txt) per rule. For example, a rule about a validator that refuses negative limits can include this field.

```json
{"case":{"perform":"validate","values":{"limit":-1},"expect":{"error":"negative_limit"}}}
```

The [publisher](src/synthesis/typed.rs) uses a focus action’s resolved signature, including inherited inputs and errors. It writes a sibling flow named `case.<focus>.<rule>` for the example. Supplied values become literal arguments. The remaining inputs become named flow parameters. The sibling carries the proposed check and the selected action references it explicitly, retaining its previous checks. An expected error or unsuccessful completion has no exported result.

A new goal can pair `new_flow` with `case.declare` to introduce a query or command using existing domain types. Only a new command can propose state changes. Each change needs a field and a record target and takes its condition from the reviewed rule. The model sees domain type names, storage keys and field names, and eligible action signatures. An action that depends on a locked action template is omitted.

The second pass must preserve the case. The compiler validates the candidate package before any of its changes or source lines count. The report records `case_flow` on accepted decisions, diagnostics for invalid cases, and totals for added calls, actions and changes. Prose-only proposals remain valid when the evidence supports no concrete example.

The [five-product replay script](../../tools/reconcile_examples.py) selects the archived strategy automatically. Use `--replay v3` for typed cases and `--replay v2` for the original check-only prompts. Verification always follows the saved strategy.

`--behavior-only` selects this policy explicitly and implies `--code-lines`. `--behavior-only=false` selects the old trace experiment. Verification follows the recorded policy, including earlier behavior packages. The [line search](#how-the-search-works) and historical results below describe the trace experiment.

## Run from the workspace root

Keep Git repositories at these paths. The commit named in each seed's `model.notes.revision` must be present in the local object database. The CLI reads Git objects and ignores working tree edits.

| Seed under `examples/` | Checkout under `data/checkouts/` | Upstream |
|---|---|---|
| docker-compose | docker-compose | docker/compose |
| redis | redis | redis/redis |
| pandas | pandas | pandas-dev/pandas |
| kubernetes | kubernetes | kubernetes/kubernetes |
| github-actions-runner | github-actions-runner | actions/runner |

```sh
cargo build --release --locked -p spec-reconciler -p spec
target/release/spec-reconciler --seeds examples/open-source.yaml --target 95 --jobs 8 --max-requests 16 --reasoning-effort xhigh
target/release/spec check build/reconciled
target/release/spec-reconciler --seeds examples/open-source.yaml --verify
```

Use `--seeds examples/open-source.yaml` to read the [workspace](../../examples/open-source.yaml) and resolve each member's modules. Member IDs select the checkout profiles. By default the reconciler visits every member and writes a portable product under `<out>/<id>/main.yaml`. Use `--project redis` to limit the run. Repeat the flag for multiple products. `--seeds`, `--checkouts`, `--out` and `--cache` customize paths. Keep the output directory separate from the seeds. The CLI exits with 0 when every selected target is met, 3 when a valid run ends below its target, and 1 for a processing or verification error.

### Reviewing a result

Add a [human note or lock](../../FORMAT.md#human-notes-and-locks) in the seed or in `<out>/<project>/main.yaml`. Edit it in the same place to change or remove it. For instance, lock just the validated flow so that the feature can still gain other flows.

```yaml
configure-project:
  goal: Check the project and choose which services to run.
  flows:
    validate-project:
      lock: true
      note: Keep the quiet-mode guarantee explicit.
      as: operator
      story: Check the merged configuration before starting services.
      checks:
        quiet: A valid configuration passes quietly.
```

Run reconciliation again with the same output directory. It starts from the current seed, restores locked declarations from the published package and counts their valid links toward the baseline. A target never overrides a lock. A note alone allows the surrounding content to regenerate. The model receives neither annotation. The reconciler preserves YAML values and may normalize formatting.

If protected edits conflict, a note loses its owner or the published file changes during the run, reconciliation stops before replacing the package. Resolve the conflict in the source where you made the edit. Run `--verify` or `compress` after reconciling your changes. Compression keeps reviewed declarations in the readable core.

### Count product and workspace links

```sh
target/release/spec-reconciler coverage workspaces/kubernetes/workspace.yaml \
  --project kubernetes --revision 0e29604183f53c11154cbe6d48b7a4ab79f06fd4
```

The command takes a product or workspace YAML entry, a [custom profile](#additional-source-profiles) or one of the five built-in profiles, and a full Git revision. It runs offline. Each member gets a count of linked production lines. The workspace total is the union of those lines within that checkout. The denominator includes all eligible production files in the profile. See the [worked example](../../workspaces/kubernetes/README.md).

Only direct `code` links and non-test model sources for the selected revision can add lines. The measurement skips plain URLs and entries marked `url` or `test`, even when they point to a pinned line range. After the usual path and generated-file filters, the measurement removes blank lines, comment-only lines, [reviewed test helpers and test-only preprocessor branches](src/lines.rs). The `excluded_test_lines` field counts only these additional exclusions inside otherwise eligible files. The filters are specific to the measured repositories. Source links measure traceability and say nothing about whether tests ran or how completely a behavior is described.

### The 95% interface experiment

The historical line search used three options. To reproduce it, select `--behavior-only=false`.

* `--code-lines` applies the same exclusions to the target, gains and per-file ranges. Saved reports without `excluded_test_lines` retain their original scope on replay. GitHub line numbers still address the original file.
* `--implementation-details` adds structural observations such as imports, field declarations, constants and calls. These can support a range even when they say little about user-visible behavior. Compare the direct check sites with the wider links.
* `--reasoning-effort xhigh` uses a source prompt focused on branches and outcomes. The report records token counts and the ranges supplied in requests with usable responses. The client discards reasoning text.

Use `--target 95 --jobs 8` with those flags for one source run.

### Inference

The default model name is `deepseek-v4-flash`. Use `--model` to match the model served by your local OpenAI-compatible chat endpoint. Set `SPEC_INFERENCE_URL` to a base URL ending in `/v1`, or put the base URL in `data/inference-url.txt`. The fallback is `http://127.0.0.1:8000/v1`. Only loopback and private addresses are accepted. The client disables proxies and redirects. Use this mode with code you are authorized to send to that endpoint. Trace requests send a product name, roles, a path and bounded excerpts from that file. Behavior synthesis sends the relevant feature and excerpts across files. The reviewer also receives the draft rules.

* `--offline` uses syntax analysis and existing responses only. For syntax-only line extraction choose `--behavior-only=false --offline --cache build/empty-cache --out build/static` with an empty cache. Default behavior synthesis needs cached answers to add proposals offline.
* `--max-requests` limits new calls per project, including repairs. `--jobs` limits concurrent requests. Successful responses are cached by the SHA-256 of the full request in `data/reconciler/cache/`. A fresh run can add evidence to that cache. Invalid responses are counted as failures and skipped.
* `--verify` uses the saved settings and answer archive for each output, bypassing the live cache and network. It re-parses Git blobs, rechecks quotes, repeats the search and compares the compiled YAML, file table, review seed digest and coverage report. Runtime request counters are historical. Use the same version of the reconciler for replay.

## How the search works

The following steps apply to `--behavior-only=false`.

1. Compile the seed with `spec`. Start with the union of its pinned line links. Without `--code-lines`, count physical lines including blanks and comments in production files under the project-specific roots in [source.rs](src/source.rs). Exclude tests, examples, generated files and dependencies by path and header. Unsupported production languages remain in the denominator.
2. Parse Go, C, Python and C# with Tree-sitter. Extract guarded exits, response values, assignments, assertions, serialized fields and documented examples. Large declarations are split into sections of at most 110 lines. Recover known scalar inputs. Emit a typed query only for a complete simple scalar body with no calls or mutations. Preserve complex action signatures and effects from the seed.
3. Ask the model about parts with weak local evidence first. It can suggest a role, goal, conditions and outcomes. A proposed case needs an existing role and a literal fragment that occurs on exactly one line of its assigned part. The harness derives the link. A second pass can ask for missed parts using the remaining budget. A matching quote establishes location only. Check the interpretation during review.
4. Combine candidates by part. Keep at most seven distinct checks, favoring model cases and spread across the part. A flow range needs at least one distinct check site per 28 lines on average, no more than 36 lines before or after the outer sites, and no gap over 56 between sites. Otherwise only the single-line check links count. These thresholds are heuristics.
5. Re-rank by model evidence, simple typed queries, previously unseen modules and gain weighted by check density. Ignore candidates adding zero lines. Compile each batch and remeasure the union with the incumbent. Accept only strict gains. Stop at the requested percentage, exhaustion or `--rounds` (default five). Recompile and recount the final serialized package before publishing.

Only explicit `code` links and eligible model sources at the pinned revision count. Overlaps count once. Test links, unanchored files, foreign revisions and arbitrary metadata earn no credit. An out-of-bounds range in a measured file is an error.

## Compress the results

For the historical trace experiment, run `target/release/spec-reconciler compress` after reconciliation. Use `target/release/spec-reconciler explain --project pandas --symbol DataFrame.merge` to inspect a single operation, or `expand` to recover the exact full packages. The [compression guide](COMPRESSION.md) covers source lookup, the optional portable archive, the smaller checkout-backed format and the five-project measurements.

## Read the results

Each `build/reconciled/<project>/` directory has four files.

| File | Use |
|---|---|
| `main.yaml` | Portable product package. Reviewed declarations remain intact. Proposed checks belong to a user goal and carry `basis: proposed`. Only the historical line search generates `source.` features. |
| `files.csv` | Per-file counts and inclusive linked, check-site and remaining ranges. Sort by `unlinked_lines` to plan a review. |
| `report.json` | Baseline, target, decisions on individual drafts, inference statistics and digests. `witness_lines` counts distinct lines cited by generated checks. |
| `proposals.json` | Saved answers keyed by request digest, including quote fragments and rejected cases needed for replay. Treat them as unreviewed input. |

Inspect the largest uncovered files and a sample of proposed checks against their source. The search can find implementation details that deserve no product-level promise. Review intent, failure paths, action kinds and effects before promoting any generated behavior into the maintained examples.

## Historical five-project line search

These results use the pinned revisions in the five reviewed packages at `541e4c5`. The target run used five rounds, a warm cache of 393 DeepSeek V4 Flash responses and four new requests per project, including one repair each. The preliminary extraction skipped malformed or truncated responses. All 20 new requests succeeded. The validator rejected 1,851 individual cases and the compiled packages retained 8,069 model checks.

| Project | Production | Seed links | Combined links | Generated check lines | Model checks | Syntax-only limit |
|---|---:|---:|---:|---:|---:|---:|
| Docker Compose | 46,558 | 343 | 23,282 | 3,236 | 424 | 59.55% |
| Redis | 240,307 | 104 | 120,155 | 15,480 | 1,049 | 50.99% |
| pandas | 348,475 | 145 | 174,242 | 16,673 | 976 | 55.36% |
| Kubernetes | 976,085 | 1,464 | 488,050 | 70,389 | 4,907 | 54.17% |
| GitHub Actions runner | 141,234 | 1,694 | 70,620 | 7,910 | 713 | 53.53% |
| **All five** | **1,752,659** | **3,750** | **876,349** | **113,688** | **8,069** | |

The combined run stopped at the target and reached **50.001%** linked lines. Generated checks point to **6.49%** of production lines directly. The syntax-only limit comes from a separate line search equivalent to `--behavior-only=false --offline --cache build/empty-cache --out build/static --target 100` until all candidates were exhausted. The difference in stopping conditions makes the two columns unsuitable for estimating the model's incremental contribution. Use the proposed checks to assess whether it adds useful product meaning.

Verification reproduced all five packages without inference. An independent comparison against the original 6,702-file inventory matched the per-file line unions and confirmed the original reviewed features and source catalogs were preserved.

### Additional source profiles

Pass `coverage --profile path/to/source-profile.yaml` instead of `--project` to measure a local Git checkout without changing the built-in inference profiles. The YAML profile specifies a new project name, a single checkout directory under `--checkouts`, a source URL prefix containing `{revision}`, and include and exclude regular expressions on repository-relative paths. Common exclusions for generated files and test directories still apply. Links append the file path and an inclusive `#L12-L18` range. This adds local coverage support only.

```yaml
project: sample
checkout: sample
source: https://example.org/team/sample/blob/{revision}/
include: '^src/'
exclude: '/fixtures/'
```

### YAML compactness

`assess` reports compactness separately from the behavioral counts. Use `size` without an inventory for comparisons between products. Choose peers whose scope and depth are comparable.

```sh
target/release/spec-reconciler size examples/redis/main.yaml \
  --peer examples/pandas/main.yaml --peer examples/docker-compose/main.yaml
```

The measurement counts the product entry and each referenced model and platform document once. It includes comments, whitespace and UTF-8 text. Screenshots, test data, unreferenced YAML and sidecar evidence stay outside this reading footprint. Gzip uses level 6 separately per file. The gzip fraction is compressed bytes divided by raw bytes. It describes transport cost and repetition. Use the [compression guide](COMPRESSION.md) to account for archives, indexes and any required external checkout.

Bytes per flow and peer medians are diagnostics. Splitting one journey into many flows or dropping typed detail can lower the ratio. Review action counts, platform scope and behavioral results alongside it. No peer-size threshold changes pass or fail outcomes.

For revisions of one product, pass `--baseline previous/main.yaml`. Saved-byte fields appear only if both products compile and have identical resolved documents, including declaration order. A negative value means growth. Changes to comments and formatting can qualify, so review readability separately. This comparison does not guarantee byte-for-byte restoration of the original files.

## Assess externally observable behavior

Use `assess` with any compiled product package. A source profile, model endpoint and implementation checkout are optional. The command reads files offline and prints JSON. It never executes an adapter.

Choose cases from an independent requirements list before inspecting the candidate spec. Group by the behaviors that matter to that product. For example, a UI can expose visible states and keyboard navigation, a library can expose exact return values, and a persistence service can expose outcomes after a repeated request. Leave irrelevant dimensions out. Keep a required but undescribed case in the inventory with no binding.

Save this inventory as `inventory.yaml` to check a literal outcome in the existing Redis example.

```yaml
product: Redis
revision: demo
cases:
  - id: write
    group: command
    binding:
      flow: replace-value
      target: {kind: result, step: replace, expected: OK}
```

```sh
target/release/spec-reconciler assess examples/redis/main.yaml --inventory inventory.yaml
```

Each case needs a unique ID and a group. A binding selects a flow and optionally freezes the exact flow condition with `when`. Two targets are supported.

- `kind: check` selects a named flow check. `expect` pins its exact text. If the check has its own condition, copy it into `target.when`. An absent condition matches only an unconditional check. `expected` specifies the independent observation, such as a boolean, structured JSON value or named test verdict.
- `kind: result` selects a step with a literal expected result. The value in `expected` must match both the spec and the recorded observation.

Give the test runner the product revision and the reported SHA-256 of the exact inventory bytes. Pass a JSON file to `--observations` with the same `revision`, the `inventory_sha256` digest and a `results` array. By default each result carries a case ID, actual JSON value and a nonempty evidence reference. The runner is trusted to collect the correct evidence. References are recorded without fetching or authenticating them. Editing the inventory requires a new matching batch. Reviewers must still check that test inputs and assertions justify each mapping.

The denominator includes every inventory case. `unmapped` means no binding. `missing` means the selected expectation is absent. `changed` means the condition or expected outcome drifted. A matching declaration is `unobserved` until evidence arrives, then `passed` or `failed`. Compare groups and individual gaps before looking at totals. Counts are scoped to the inventory and cannot establish whole-product equivalence. A successful command means the report was computed. CI can require `observations_passed == total` for a fully observed release gate. Invalid inputs and mismatched batches fail the command.

### Require several observations for one case

When the same expectation must hold in several settings, declare each required member in the inventory.
For example, check the Redis write above through two independent clients.

```yaml
product: Redis
revision: demo
cases:
  - id: write
    group: command
    rule:
      kind: all_required
      members: [primary-client, secondary-client]
    binding:
      flow: replace-value
      target: {kind: result, step: replace, expected: OK}
```

Run the inventory assessment again to obtain its new digest.
In the observation file, use the following entry in the `results` array.

```json
{
  "id": "write",
  "members": [
    {"id": "primary-client", "actual": "OK", "evidence": "run/7/primary"},
    {"id": "secondary-client", "unavailable": "client offline", "evidence": "run/7/secondary"}
  ]
}
```

This example leaves the write unobserved.
Omit a member if no evidence exists, or supply `unavailable` with a nonblank reason and evidence reference when the runner recorded why a value is unavailable.
An explicit `actual: null` is an observed JSON value.
Supply exactly one of `actual` and `unavailable` per recorded member.
Each required ID must be unique within its case.
Unknown or repeated members, a case-level verdict for a rule, or a member list for a case without a rule invalidate the batch.

For a matching declaration, all required values must equal the target’s typed `expected` value to pass.
Any mismatch fails the case even when another member has no result.
Otherwise a gap leaves the case unobserved.
Declaration drift still takes precedence.
The case contributes once to the totals, with separate member results in ID order and a diagnostic for each missing or unavailable member.
The inventory digest covers the membership list.
Adding or replacing a requirement requires a new observation batch.

### Find gaps and select reviews

Run `assess ENTRY` with any compiled product. The `declared` section lists screens without local inspections and flows without local checks or explicit step expectations. An inherited rule or a check inside a called flow can still apply. Treat these as prompts for inspection. An audit without an independent case inventory emits no behavioral score.

Use `--surfaces coverage.tsv` to audit a separately maintained product register. It works with or without `--inventory`. The optional `--observations` input requires that case inventory.

```sh
b=target/release/spec-reconciler
"$b" assess tutorial/matchday/main.yaml --review-limit 5
"$b" assess examples/redis/main.yaml --surfaces examples/redis/coverage.tsv
```

The tab-separated header is `surface`, `group`, `arguments`, `reviewed_checks`. Each occurrence retains its one-based record number and the report pins the register bytes by SHA-256. Use a dash or an empty field for an unmapped row. Otherwise supply space-separated check IDs. One unresolved ID marks the entire mapping stale. Distinct occurrences can have identical names. Maintain source locations in the discovery adapter using the same order.

The audit joins case statuses by explicit check ID. A literal result without a named check stays in the case report. A mapped row may have both passing cases and untested checks. Neither a mapping nor a shared check gives blanket credit to the whole surface. The counts of records with cases and records with unbound checks may overlap.

Review failures first, then changed or missing expectations and broken references, unmapped requirements, unobserved cases and uncovered surfaces, missing case bindings, and finally local authoring hints. Within a priority the queue rotates across groups in stable order. `--review-limit` controls suggestions only. Zero keeps all diagnostics and suppresses suggestions. This offline review does not schedule inference or change any product.
