# Baseline review of five open-source products

This study describes the five products at revision `7cdcd65`, before the compiler supported typed call arguments, per-call outcomes and keyed changes. The [follow-up comparison](PHASES.md) measures those extensions. Use the [catalog](README.md) for current counts and the [format reference](../FORMAT.md#typed-calls) for current syntax. Product links below open the maintained examples.

At the baseline, a reviewer could trace a table through pandas in prose. The compiler could check the type names on a merge but could not tell which table the caller supplied. This gap motivated the first grammar experiment.

## What changed in the five studies

The first drafts had 15 features, 53 flows, 54 actions and 56 checks combined. Each focused on one path. For each project the next passes inventoried the public surface, grouped operations by user goal, linked actions across features, and traced failures and recovery through issue discussions, source and tests. The last pass checked who performs each action, what survives a retry and which source supports each outcome.

| Product | Draft flows | First expansion | Composed workflows | Wider contracts | Reviewed flows | Actions | Checks |
|---|---:|---:|---:|---:|---:|---:|---:|
| [Docker Compose](docker-compose/main.yaml) | 10 | 33 | 55 | 69 | 72 | 65 | 78 |
| [Redis](redis/main.yaml) | 11 | 34 | 69 | 87 | 91 | 84 | 101 |
| [pandas](pandas/main.yaml) | 10 | 38 | 67 | 84 | 91 | 78 | 104 |
| [Kubernetes](kubernetes/main.yaml) | 11 | 28 | 57 | 91 | 95 | 83 | 96 |
| [GitHub Actions runner](github-actions-runner/main.yaml) | 11 | 34 | 64 | 87 | 90 | 78 | 94 |

A flow can be a whole release or a single bounded operation. Only declarations count here. Reusing a flow does not inflate the total. A check is a distinct named expectation. A source link records why we believe it. An upstream test run gives separate evidence about the build.

### Scope and omissions

| Study | Inventory at the checked-out revision | What the examples cover | Important limits |
|---|---|---|---|
| [Compose model](docker-compose/model.yaml) | 35 top-level commands in the generated CLI reference. All 35 occur in the study, including the Bridge family. | Model resolution, profiles, images, creation and scale, dependencies, one-off commands, diagnostics, live edits, lifetime and conversion. | Only selected switches and interactions. The experimental alpha tree and Docker Engine internals are outside scope. |
| [Redis model](redis/model.yaml) | 480 definitions under `src/commands`. The study references 103 across all 18 groups. | Keys and expiry, transactions, data structures, rankings, location, streams, subscriptions, scripts, persistence, routing and operations. | These are logical client replies. RESP encodings, arbitrary scripts, module APIs, replication internals and election behavior need separate work. |
| [pandas model](pandas/model.yaml) | 1,648 distinct names collected from autosummary lists on the reference pages. 72 names are used across ten reference sections. | I/O, indexing, alignment, mutation, dtypes, joins, reshaping, grouped operations, dates, windows and testing. | The inventory includes attributes and aliases. The table representation preserves order, duplicate labels and dtype names, with limited fidelity for arbitrary objects, storage sharing and extension arrays. |
| [Kubernetes model](kubernetes/model.yaml) | 1,175 operation IDs on 588 paths in `api/openapi-spec/swagger.json`. 23 named routes link directly to checks. | Jobs, CronJobs, workloads, placement, readiness, scaling, disruption, networking, storage, API consistency and policy. | Many steps are controller decisions with no matching HTTP operation. External drivers, live networking, admission plugins and distributed failure combinations remain open. |
| [Runner model](github-actions-runner/model.yaml) | 24 identifiers in three specific registries, comprising 4 listener options, 5 step files and 15 log commands. All three sets are represented. | Registration, sessions, leases, dispatch, workspace setup, containers, shells, cancellation, background work, composites, file commands and completion. | Registry counts exclude large parts of the worker. Hosted workflow scheduling, remote retention and third-party action code belong outside this repository. |

These denominators measure different things. A claim that an operation is represented means there is a specific example or explicit comparison involving it. None of the rows measures a percentage of product behavior.

## Five paths through history and code

For each product, open `main.yaml` at the named flow. Follow the check ID into `model.yaml` using `supports`. Each of the 473 baseline checks had a source at the reviewed commit. The original six entries per product in `notes.history` recorded an issue, the question it raised, the relevant flow and a finding. Reports can describe earlier releases. Resolve conflicts using the selected revision.

### Compose — a process exits while monitoring starts

Follow `test-release` → `return-test-status` → `capture-fast-exit`. The [exit-status report](https://github.com/docker/compose/issues/9778) asks whose exit code reaches CI. A [separate monitor fix](https://github.com/docker/compose/commit/4ede2fa49f6947a92c000421736ae6653b38691b) shows an earlier assumption in that question. The monitor has to observe the exit at all.

1. Compose takes a snapshot of the containers.
2. A short task starts and exits before the subscription is live.
3. Reading events from the saved time closes that gap. The [regression test](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/pkg/compose/monitor_test.go#L679) would otherwise wait forever.

The spec separates seeing the exit from choosing its status. In `clean-selected-volumes` and `retain-busy-resources` it similarly separates selection, ownership and current use. A retry after an external user releases a volume can remove something the first call had to keep.

The local CLI also exposed a distinction in `render-config`. The fixture has two active services, db and web, and two tools behind a disabled profile. One tool, migrate, depends on db.

| Invocation | Observed service set | Reason |
|---|---|---|
| `config --format json migrate` | db, migrate | [Normal rendering](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/cmd/compose/config.go#L220-L230) passes the selected service to the project loader. |
| `config --services migrate` | db, web | [Name listing](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/cmd/compose/config.go#L561-L585) loads the active project without that selection. |
| `config --no-interpolate migrate` | All four services | [Raw rendering](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/cmd/compose/config.go#L305-L315) warns that service filtering is disabled. |

### Redis — the payload and a delivery have different identities

Follow `process-entry`, `retain-until-acked` and `ack-deleted-payload`. The [request to combine acknowledgement and removal](https://github.com/redis/redis/issues/6399) and the [later fix for deleted IDs](https://github.com/redis/redis/commit/f1d498b54b84246b8cc287cb52e938e754a33555) lead to two scenarios. The table records replies observed on the local server. Each scenario starts with one payload and a pending delivery in each of two groups.

| Scenario | First group runs `XACKDEL … ACKED` | Second group runs it |
|---|---|---|
| Payload still exists | Reply `[2]`. Stream length stays 1. | Reply `[1]`. Length falls to 0. |
| Producer already ran `XDEL` | Reply `[1]`. The second group still has a pending ID. | Reply `[1]`. That group clears its pending ID. |

The [upstream test](https://github.com/redis/redis/blob/3265c9f52ca35a0a8c8198073be947fb81a01b2a/tests/unit/type/stream-cgroups.tcl#L2115) explains why a single `deleted` flag is insufficient. `Payload` has a stream and ID. `Delivery` also has a group. The grammar can declare both keys. At the baseline, only the action’s prose could identify which record each call affected. The [current grammar](../FORMAT.md#3-identify-records-and-describe-changes) also accepts a typed target.

### pandas — aggregate counts conceal row errors

The [multicolumn explode discussion](https://github.com/pandas-dev/pandas/issues/46084#issuecomment-1101943322) and [empty-list fix](https://github.com/pandas-dev/pandas/commit/2455f88ba955ba16f3d50521b2e7cf3df5dc1f32) led to `pair-lists`. Construct a table with these two rows.

| Row | Products | Quantities |
|---|---|---|
| 1 | `[A, B]` | `[1]` |
| 2 | `[C]` | `[2, 3]` |

Both columns contain three elements in total. Each row is incompatible. The local build raised `ValueError`, as in the [regression test](https://github.com/pandas-dev/pandas/blob/d83b825eb8320af0bc7a7ba65df299a89f34ff87/pandas/tests/frame/methods/test_explode.py#L366). The input and error type fit the grammar. Describing the equality of lengths per row still takes prose.

Two further checks exposed information that a table of records loses. `pick-label` can return a Series or a frame according to index multiplicity. `chained-assignment` leaves the owner unchanged and issues a warning. `edit-owner` changes the owner and preserves an earlier shallow extract. At the baseline, the signature could declare a result union. The caller could not select a specific result or a nonfatal warning for an individual invocation.

### Kubernetes — retry, observation and replacement are separate decisions

The [zero retry report](https://github.com/kubernetes/kubernetes/issues/102959) prompted `handle-counted-failure`. A limit on counted failures does not establish exactly one execution. When retry is allowed, [backoff was restored separately](https://github.com/kubernetes/kubernetes/commit/fd8d92a29d188c55b8e21e1eb2742122c8bed7ea). In `delay-retry`, a 10-second base delay, three failures and a 60-second cap imply a 40-second delay. After 15 seconds, [the calculation](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/pkg/controller/job/backoff_utils.go#L255) leaves 25 seconds.

The [StatefulSet rollback discussion](https://github.com/kubernetes/kubernetes/issues/67250#issuecomment-5026091126) also illustrates why the revision matters. `wait-for-predecessor` describes an ordered rollout blocked on an existing member. `replace-revision` describes a different recovery policy with a complete interruption. At this pin the [feature table](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/pkg/features/kube_features.go#L2167-L2170) gives `StatefulSetRecreateStrategy` different defaults under 1.37 and 1.38 emulation. The [strategy definition](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/staging/src/k8s.io/api/apps/v1/types.go#L119-L127) requires termination of all old members before replacements.

### Runner — cleanup can be correct without starting a worker

The [single-use registration request](https://github.com/actions/runner/issues/510) and [cleanup discussion](https://github.com/actions/runner/issues/1364) motivated `ephemeral-job`. The [acknowledgement change](https://github.com/actions/runner/commit/802fd9c0bf3716a3b3da056a79913931820e2776) adds an important branch. When a request disappears during acknowledgement an ephemeral runner exits successfully and proceeds to local cleanup. A persistent listener logs the failed acknowledgement and continues acquisition. See the [listener branch](https://github.com/actions/runner/blob/55f52e57985ab40b2bce0e5747564787525abaae/src/Runner.Listener/Runner.cs#L706-L731) and [cleanup condition](https://github.com/actions/runner/blob/55f52e57985ab40b2bce0e5747564787525abaae/src/Runner.Listener/Runner.cs#L890-L902).

Inside a running job, `tolerate-nested-failure` separates a failed outcome from a successful conclusion. `cancel-background` separates deliberate cancellation from a failure that already occurred. Neither can be recovered from the final exit code alone.

## What the baseline compiler checked

The [comparison data](comparison/experiments.csv) contains five unchanged controls and 16 edits to these products. The baseline compiler accepted all five controls and rejected eight edits. It caught invalid roles, types, state values, instructions, evidence and recursive calls. It accepted incompatible table types at opposite ends of a pipeline and a reversed runner workflow. The [follow-up study](PHASES.md#what-the-compiler-caught) shows how explicit data dependencies changed those results.

## Reviewing the evidence locally

Run `cargo run --locked -- check examples` from the repository root to validate the current YAML without upstream files. For source analysis, use the pinned repositories under `data/checkouts/`. Git ignores this directory.

The following shell block clones all five repositories with history. These are large downloads. To work on just one product, keep only its row between the two `REVISIONS` markers. The block leaves existing checkouts untouched and reports a revision mismatch. The [interface generator](PHASES.md#expand-the-current-examples) also requires clean working trees.

```sh
(
set -e
mkdir -p data/checkouts
while read -r name repo revision
do
  path="data/checkouts/$name"
  if [ ! -e "$path" ]; then
    git clone --no-checkout "https://github.com/$repo.git" "$path"
    git -C "$path" checkout --detach "$revision"
  fi
  if [ "$(git -C "$path" rev-parse HEAD)" != "$revision" ]; then
    echo "Expected $path at $revision" >&2
    exit 1
  fi
  echo "$name $revision"
done <<'REVISIONS'
docker-compose docker/compose 7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5
redis redis/redis 3265c9f52ca35a0a8c8198073be947fb81a01b2a
pandas pandas-dev/pandas d83b825eb8320af0bc7a7ba65df299a89f34ff87
kubernetes kubernetes/kubernetes 0e29604183f53c11154cbe6d48b7a4ab79f06fd4
github-actions-runner actions/runner 55f52e57985ab40b2bce0e5747564787525abaae
REVISIONS
)
```

For a quick audit, find `ack-deleted-payload` in the [Redis product](redis/main.yaml), follow the check to its pinned Tcl test in the [model](redis/model.yaml), then inspect the change with `git -C data/checkouts/redis show f1d498b54`.

### Tests run during the baseline study

| Product | Local validation | Boundary |
|---|---|---|
| Compose | Go tests in `internal/devwatch`, `internal/depgraph`, `pkg/...` and `cmd/compose` produced 1,745 passing test and subtest events. A local CLI build verified profile selection, overrides, raw rendering, validation and incompatible flags without a daemon. | Docker daemon access was denied. The linked end-to-end scenarios were read, without running containers. |
| Redis | 26 selected Tcl suites against the locally built server reported 3,378 passing cases and 17 ignored cases. Local client probes also checked expiry, counts, transaction errors and independent group acknowledgements. | Standalone probes used a disposable Unix socket. No full Cluster or Sentinel failover exercise. |
| pandas | 64,027 passed, 4,007 skipped and 203 expected failures across reshape, copy, groups, windows, resampling, indexing, frame and Series methods, CSV and JSON. Additional probes checked exact values and warnings. | Source build on Python 3.13. Optional engines and the entire backend matrix were outside scope. |
| Kubernetes | 8,487 Go test and subtest passes in selected controllers, registries, scheduling plugins, probes, authorization, API machinery and endpoint tests. | No live cluster. The port-exhaustion test skipped. |
| Runner | All 1,165 tests in the local .NET test assembly passed after preparing the expected build metadata and Node runtime. | No registration with a live service and no hosted workflow execution. |

Upstream suite totals include tests unrelated to the specified cases. They establish that the selected upstream code ran in this environment. They do not establish a one-to-one correspondence between tests and checks.
