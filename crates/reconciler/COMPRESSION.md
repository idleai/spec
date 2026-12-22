# Compression after reconciliation

Run `compress` on a finished reconciliation. Keep the reviewed product spec as the place to describe workflows, types, outcomes and state changes. Read the proposed cases for one operation together. Fetch implementation evidence for that operation when checking a claim.

This is an optional, deterministic stage in `spec-reconciler`. It requires no inference. It preserves the current CDDL and the original reconciled packages.

## Historical example

The [original 50% line search](README.md#historical-five-project-line-search) split pandas `DataFrame.merge` into three flows because the declaration was longer than a source section. One role and goal now cover seven proposed cases. Two of them appear below in the form stored by the compressor.

```yaml
source: https://github.com/pandas-dev/pandas/blob/d83b825eb8320af0bc7a7ba65df299a89f34ff87/
proposed:
  pandas/core/frame.py:
    DataFrame.merge@16265:
    - as: analyst
      story: Merge two DataFrames or a named Series with database-style joins
      cases:
        16293:
          when: Both key columns contain null values
          expect: Rows with null keys are matched against each other
        16377:
          when: validate is 'one_to_one' and keys are duplicated in either input
          expect: A validation error is raised
```

The file, declaration start and pinned revision identify the operation. The keys under `cases` identify the [null-key rule](https://github.com/pandas-dev/pandas/blob/d83b825eb8320af0bc7a7ba65df299a89f34ff87/pandas/core/frame.py#L16293) and the [validation rule](https://github.com/pandas-dev/pandas/blob/d83b825eb8320af0bc7a7ba65df299a89f34ff87/pandas/core/frame.py#L16377). Both are proposals. The citations here point into a docstring. A source match establishes a location, and a reviewer still needs to check the rule.

A long declaration can have more than one purpose. Grouping requires the same file, declaration, role and story. Differences in preconditions, outputs, exceptions and line numbers remain explicit. Declarations that share a name stay separate. The three ranges for this example remain 16265–16372, 16374–16481 and 16483–16507. A lookup of line 16373 returns no match.

## Run and inspect

The `source.` sections in this example come from the optional line search. The default [behavior synthesis](README.md#typed-cases) keeps proposed checks in product flows. To try the source lookup below, prepare the [pinned Redis and pandas checkouts](../../examples/ANALYSIS.md#reviewing-the-evidence-locally) and run the following from the repository root. Choose a fresh cache directory to run without saved model responses.

```sh
cargo build --locked --release -p spec -p spec-reconciler
target/release/spec-reconciler --behavior-only=false --offline --cache build/empty-cache \
  --project pandas --project redis --out build/trace --target 50
target/release/spec-reconciler compress --project pandas --project redis --out build/trace
target/release/spec check build/compact
target/release/spec-reconciler explain --project pandas --symbol DataFrame.merge
target/release/spec-reconciler explain --project redis --at src/t_stream.c:4411 --details
target/release/spec-reconciler expand --project pandas --project redis --to build/restored
target/release/spec check build/restored
```

This offline run uses syntax observations. The historical run also included model proposals. The reconciler can exit with status 3 if a valid package falls below the requested target. In that case you can still compress the result.

Use `--out` for the original reconciled packages and `--compact` for the compressed directory. Without `--project`, compression and expansion process all five profiles. `explain` requires one product. A symbol can return multiple declarations. A file and line selects the declaration whose cited range or check includes that line. The report also lists overlapping model sources and their supported checks. A lookup can only return operations included in that run.

To omit the observation archive, keep the pinned Git objects and this version of the reconciler available.

```sh
target/release/spec-reconciler compress --project redis --out build/trace \
  --source-only --compact build/compact-source
target/release/spec-reconciler expand --project redis --compact build/compact-source --to build/restored-source
```

Expansion regenerates missing observations from the checkout. Use `expand --from-source` to force this check even when the archive exists. For a portable package, expansion works without the original checkout, seed files, inference cache or model service.

## Files and guarantees

| File | Contents |
|---|---|
| `main.yaml` | Valid product spec with the reviewed feature and flow definitions, inlined model, shared role and scalar type declarations. |
| `cases.yaml` | Proposed goals and conditional outcomes by declaration and source line. This is a reconciler file separate from the product grammar. |
| `index.json` | Original section order, ranges and per-check source lines. Multiple facts on the same line use a selector to recover the exact observation. |
| `observations.json` | Optional portable record of the selected static facts, signatures and source summaries. The extractor regenerates default guards from the fact kind and symbol. |
| `manifest.json` | Format version, project, pinned revision, measurements and SHA-256 digests. |

Compression checks the original package digest and linked line count, compiles the core, then reconstructs the full YAML from staged files and compares every byte before publishing. Expansion checks file digests, uses the original flow renderer, checks the rebuilt digest and compiles the result. These are reproducibility checks. The files describe a frozen revision. Make edits in the reviewed spec or extractor and regenerate the package.

## Historical results across five projects

Sizes are decimal MB before ZIP compression. Tokens are approximate DeepSeek V4 Flash counts over chunks without chat framing.

| Representation | MB | Tokens | Directly recoverable evidence |
|---|---:|---:|---|
| Original reconciled YAML | 55.53 | 16.27M | All claims and links |
| Portable compact package | 19.94 | 5.42M | All claims and links using the reconciler |
| Compact package with checkout | 6.72 | 1.90M | All claims and links using the reconciler and pinned Git objects |
| Reviewed spec and proposed cases alone | 2.52 | 534K | Reviewed sources and individual proposed cases |

The two full compact packages reproduced all five original YAML files byte for byte. All 146,005 generated links and the union of 876,349 linked lines survived. The two readable files alone cite 11,756 distinct implementation lines. The reported 50% traceability belongs to the full package with its index.

The five cores retain 524 reviewed flows. The 8,069 proposed checks from 3,474 source sections group into 3,020 distinct goals across 2,844 declarations. The other 105,619 generated checks remain accessible as source observations. Most of the reduction comes from moving mechanical details out of the reading path and representing them compactly. The compressor cannot infer missing business intent, recover a complex dataflow never extracted, or convert an unreviewed proposal into a guarantee.
