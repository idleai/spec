# Baseline review of visual products, libraries and servers

> This document records the [packages and compiler before Phases 1–3](https://github.com/idleai/spec/tree/7cdcd6520adba70fb7ee83ca16cad2094a43f6ee9aea0a44310e5db35c842024). All counts, limitations and recommendations below refer to that revision. The [follow-up comparison](PHASES.md) repeats the experiments and links the expanded studies.

**Keep the shared product, feature, flow and action structure. The first gap to address is how one call uses the result of another.** A reviewer can follow an order through a checkout or a table through pandas. Today the compiler checks an order price against the type of a screen input. It has no corresponding way to check which table reaches a merge, or which ticket a second scan uses.

This review uses the [current CDDL](../schema/spec.cddl) and [all 15 packages](README.md). The grammar and the ten visual packages are unchanged. All experiments below used disposable copies.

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

For each product, open `main.yaml` at the named flow. Follow the check ID into `model.yaml` using `supports`. Each of the 473 documented checks has a source at the reviewed commit. The six entries per product in `notes.history` record an issue, the question it raised, the relevant flow and a finding. Reports can describe earlier releases. Resolve conflicts using the selected revision.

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

The [upstream test](https://github.com/redis/redis/blob/3265c9f52ca35a0a8c8198073be947fb81a01b2a/tests/unit/type/stream-cgroups.tcl#L2115) explains why a single `deleted` flag is insufficient. `Payload` has a stream and ID. `Delivery` also has a group. The grammar can declare both keys. The action’s prose still has to tell us which record each call affects.

### pandas — aggregate counts conceal row errors

The [multicolumn explode discussion](https://github.com/pandas-dev/pandas/issues/46084#issuecomment-1101943322) and [empty-list fix](https://github.com/pandas-dev/pandas/commit/2455f88ba955ba16f3d50521b2e7cf3df5dc1f32) led to `pair-lists`. Construct a table with these two rows.

| Row | Products | Quantities |
|---|---|---|
| 1 | `[A, B]` | `[1]` |
| 2 | `[C]` | `[2, 3]` |

Both columns contain three elements in total. Each row is incompatible. The local build raised `ValueError`, as in the [regression test](https://github.com/pandas-dev/pandas/blob/d83b825eb8320af0bc7a7ba65df299a89f34ff87/pandas/tests/frame/methods/test_explode.py#L366). The input and error type fit the grammar. Describing the equality of lengths per row still takes prose.

Two further checks exposed information that a table of records loses. `pick-label` can return a Series or a frame according to index multiplicity. `chained-assignment` leaves the owner unchanged and issues a warning. `edit-owner` changes the owner and preserves an earlier shallow extract. The action signature can declare a result union. It cannot link a particular member of the union or a nonfatal warning to an individual invocation.

### Kubernetes — retry, observation and replacement are separate decisions

The [zero retry report](https://github.com/kubernetes/kubernetes/issues/102959) prompted `handle-counted-failure`. A limit on counted failures does not establish exactly one execution. When retry is allowed, [backoff was restored separately](https://github.com/kubernetes/kubernetes/commit/fd8d92a29d188c55b8e21e1eb2742122c8bed7ea). In `delay-retry`, a 10-second base delay, three failures and a 60-second cap imply a 40-second delay. After 15 seconds, [the calculation](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/pkg/controller/job/backoff_utils.go#L255) leaves 25 seconds.

The [StatefulSet rollback discussion](https://github.com/kubernetes/kubernetes/issues/67250#issuecomment-5026091126) also illustrates why the revision matters. `wait-for-predecessor` describes an ordered rollout blocked on an existing member. `replace-revision` describes a different recovery policy with a complete interruption. At this pin the [feature table](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/pkg/features/kube_features.go#L2167-L2170) gives `StatefulSetRecreateStrategy` different defaults under 1.37 and 1.38 emulation. The [strategy definition](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/staging/src/k8s.io/api/apps/v1/types.go#L119-L127) requires termination of all old members before replacements.

### Runner — cleanup can be correct without starting a worker

The [single-use registration request](https://github.com/actions/runner/issues/510) and [cleanup discussion](https://github.com/actions/runner/issues/1364) motivated `ephemeral-job`. The [acknowledgement change](https://github.com/actions/runner/commit/802fd9c0bf3716a3b3da056a79913931820e2776) adds an important branch. When a request disappears during acknowledgement an ephemeral runner exits successfully and proceeds to local cleanup. A persistent listener logs the failed acknowledgement and continues acquisition. See the [listener branch](https://github.com/actions/runner/blob/55f52e57985ab40b2bce0e5747564787525abaae/src/Runner.Listener/Runner.cs#L706-L731) and [cleanup condition](https://github.com/actions/runner/blob/55f52e57985ab40b2bce0e5747564787525abaae/src/Runner.Listener/Runner.cs#L890-L902).

Inside a running job, `tolerate-nested-failure` separates a failed outcome from a successful conclusion. `cancel-background` separates deliberate cancellation from a failure that already occurred. Neither can be recovered from the final exit code alone.

## Comparing the same concerns across both groups

| Concern | Visual examples | Non-visual examples | What the comparison reveals |
|---|---|---|---|
| A second attempt against the same record | [Eventbrite](eventbrite/main.yaml) scans an issued ticket twice. [Fresha](fresha/main.yaml) moves an appointment while keeping linked forms. | Redis repeats `XACK` and Compose retries volume removal. | Keys and transitions describe the record. A repeated call cannot explicitly reuse the first call’s record identity. |
| A derived value is used later | [Booking.com](booking-com/main.yaml) previews a room before ordering. [Upwork](upwork/main.yaml) prices an optional boost before submission. | pandas carries typed tables from parsing to joins. The runner imports a step output. | An input signature specifies a type. Only a screen binding has a typed source for the input today. |
| A different participant completes the work | [Airbnb](airbnb/main.yaml) delegates a change decision to the host. [Turo](turo/main.yaml) has the host verify the driver. | The Kubernetes scheduler chooses a node and the kubelet observes readiness. A listener dispatches work to a runner. | Direct calls check permissions well. A role on `use` can differ from the child flow’s role. That handoff is ambiguous. |
| Time changes the answer | [Wise](wise/main.yaml) has a cancellation cutoff. [Expedia](expedia/main.yaml) releases rewards after reconciliation. | Redis observes expiry at commit. Kubernetes evaluates an elapsed delay. | `when` expresses the condition to a reader. The compiler cannot determine which clock or earlier event controls it. |
| One action has several consequences | [Duolingo](duolingo/main.yaml) awards XP for an attempt. [IFTTT](ifttt/main.yaml) archives dependent Applets on disconnection. | A runner records outcome and conclusion. A Redis move can update two memberships. | Multiple field changes fit. Quantities, fan-out and distinct instances of the same entity require explanatory text. |

### How the packages differ

| Count from the authored YAML | Ten visual | Five non-visual |
|---|---:|---:|
| Features / flows | 31 / 142 | 61 / 439 |
| Steps / calls to other flows | 348 / 42 | 921 / 404 |
| Flows with at least two steps | 141 | 226 |
| Flows that call at least two component flows | 12 | 73 |
| Flows repeating a direct call to the same action | 4 | 30 |
| Queries / commands | 51 / 64 | 171 / 217 |
| Commands declaring at least one state change | 57 / 64 | 67 / 217 |
| Individual field or record changes | 65 | 81 |
| Error-to-check links | 43 | 64 |
| Named checks / documented checks | 138 / 80 | 473 / 473 |

The two groups have similar query shares. The bigger difference is how often a command can be described with concrete before and after values. The visual examples select many Boolean and status changes. The new examples include calculated updates, external effects, commands with request-dependent targets and operations whose completion is observed later. For example, `addBalance` returns a signed integer but its new value depends on the old balance and the caller’s delta. A fabricated transition from 0 to 1 would weaken the example.

This comparison is sensitive to how the examples were written. The five projects had source and tests available. The ten visual packages use a smaller set of curated journeys, with 99 web and iOS traces and 63 bindings. The 213 single-step non-visual flows include real single-call library contracts. Forcing extra steps would make their counts more similar without improving the specifications.

## What the compiler catches

I ran `spec check` on seven unchanged controls and 29 variations of copies of six packages. All controls passed. The compiler rejected 16 variations and accepted 13. These are boundary experiments, including proposed syntax. They are not a score for the compiler.

| Single edit to the copy | Observed result | Interpretation |
|---|---|---|
| Make an attendee perform `scanTicket` or a producer perform `acknowledgeEntry`. | Both rejected | `allow` is enforced for a direct `perform`. |
| Give those actions an undefined result type, change the Boolean transition target to text, or strip all evidence from their documented checks. | All six rejected | Named types, state field values and evidence links are checked. |
| Put `use` and `perform` on the same step, or put a `checks` array on an individual invocation. | All four rejected | The current step grammar admits one instruction. Checks belong to declarations. |
| In Eventbrite or Compose, make the journey call itself. | Both rejected | The compiler checks the composition graph for cycles. |
| Change Eventbrite’s `issueOrderPrice` context slot from `Count` to `Id`. Try adding an `inputs` mapping to a pandas `perform` step. | Both rejected | The first edit has the wrong type. The second has no grammar rule for supplying an argument there. |
| Invert a ticket’s `used` transition or a delivery’s `pending` transition while keeping both values Boolean. Change each duplicate-attempt expectation to claim another success. | All four accepted | Shape validation cannot establish the intended direction of a change or the truth of a cited statement. |
| Put the attendee on the `use` of the staff check-in flow or the operator on the `use` of the Compose health decision. | Both accepted | The role exists. The child’s direct actions retain their own roles. |
| Check a ticket before purchase, move migration before health evaluation, or reverse the runner’s single-use journey. | All three accepted | An ordered list records sequence. It does not prove prerequisites or temporal correctness. |
| Change `issueOrder` to return `Id`, change `parseOrderDates` to return `Flag`, or change its `orders` argument to `Text`. | All three accepted | The names resolve, even when a downstream operation expects a different shape. |
| Replace the Kubernetes retry calculation with an immediate-retry promise, keeping the citations. | Accepted | A valid citation can support the wrong assertion. A reader must still check it. |

The distinction is visible in the [step and signature grammar](../schema/spec.cddl#L62-L143), the [call graph](../src/graph.rs#L267-L302), the [domain checks](../src/domain.rs) and the [screen input validator](../src/surface.rs#L123-L137). The [repository tests](../tests/compiler.rs) exercise real examples in both groups and check the pinned source links. They do not require network access or an upstream checkout.

## Recommendations for the minimal format

1. **Prototype an optional input reference on an action call.** Start with two direct `perform` steps in the same flow. Let the author name an earlier step as the source of an argument. Reject unknown, forward and type-incompatible references. A result from a conditional step needs an explicit availability rule. Keep the existing action signatures and screen bindings intact.
2. **Decide what a composed flow exposes.** `report-orders` calls `read-orders` and `parse-dates` with `use`. A direct-call reference alone leaves this real case unresolved. Try an explicit exported result for a child flow before allowing paths into its internals. Do not assume its last action is its return value. The last step in `receive-entry` reads the pending count while the caller needs the delivered entry.
3. **Distinguish the first and subsequent invocation.** In `check-in-ticket` and `acknowledge-entry` the same action has different expectations on consecutive calls. Try an optional reference to a subset of the action’s effective checks at a `perform` step. Preserve all inherited product rules. Verify that the second invocation can name the repeated-attempt rule and cannot borrow an unrelated check.
4. **Clarify `as` on `use` before changing validation.** Decide whether it identifies the delegator or the actor performing the child flow. A diagnostic for a surprising handoff can show both roles. The current acceptance of a mismatch does not bypass the child action’s permission check.
5. **Keep temporal rules and computed effects readable.** Make observation points, time origins and retry outcomes explicit in individual flows. Consider a small relation between two named steps only when there are several examples that need the same guarantee. Arbitrary predicates, loops, schedulers and an execution engine would add considerable complexity.

The smallest useful next trial is a paired example. Follow one checkout price into an order and one parsed table into a merge. Change each upstream result to a different but valid type. The trial succeeds if both mismatches can be diagnosed at the consuming step, the old packages still compile unchanged, and no fake screens or runnable fixtures are required.

## Reviewing the evidence locally

Check all packages with `cargo run --locked -- check examples`. The five source trees live directly under `data/checkouts/`. The directory is ignored by Git. In a fresh workspace the following commands recreate the reviewed snapshots with history, leaving an existing checkout alone.

```sh
mkdir -p data/checkouts
while read -r name repo revision
do
  path="data/checkouts/$name"
  if [ ! -e "$path" ]; then
    git clone --no-checkout "https://github.com/$repo.git" "$path" &&
      git -C "$path" checkout --detach "$revision"
  fi
  git -C "$path" rev-parse HEAD
done <<'REVISIONS'
docker-compose docker/compose 7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5
redis redis/redis 3265c9f52ca35a0a8c8198073be947fb81a01b2a
pandas pandas-dev/pandas d83b825eb8320af0bc7a7ba65df299a89f34ff87
kubernetes kubernetes/kubernetes 0e29604183f53c11154cbe6d48b7a4ab79f06fd4
github-actions-runner actions/runner 55f52e57985ab40b2bce0e5747564787525abaae
REVISIONS
```

The local study retained its inventories, intermediate packages, build copies, probes and logs in `data/analysis/`. The checked-in specifications are self-contained. For a quick audit, find `ack-deleted-payload` in the Redis model, open its pinned Tcl test, then inspect the change with `git -C data/checkouts/redis show f1d498b54`.

### What ran

| Product | Local validation | Boundary |
|---|---|---|
| Compose | Go tests in `internal/devwatch`, `internal/depgraph`, `pkg/...` and `cmd/compose` produced 1,745 passing test and subtest events. A local CLI build verified profile selection, overrides, raw rendering, validation and incompatible flags without a daemon. | Docker daemon access was denied. The linked end-to-end scenarios were read, without running containers. |
| Redis | 26 selected Tcl suites against the locally built server reported 3,378 passing cases and 17 ignored cases. Local client probes also checked expiry, counts, transaction errors and independent group acknowledgements. | Standalone probes used a disposable Unix socket. No full Cluster or Sentinel failover exercise. |
| pandas | 64,027 passed, 4,007 skipped and 203 expected failures across reshape, copy, groups, windows, resampling, indexing, frame and Series methods, CSV and JSON. Additional probes checked exact values and warnings. | Source build on Python 3.13. Optional engines and the entire backend matrix were outside scope. |
| Kubernetes | 8,487 Go test and subtest passes in selected controllers, registries, scheduling plugins, probes, authorization, API machinery and endpoint tests. | No live cluster. The port-exhaustion test skipped. |
| Runner | All 1,165 tests in the local .NET test assembly passed after preparing the expected build metadata and Node runtime. | No registration with a live service and no hosted workflow execution. |

Upstream suite totals include tests unrelated to the specified cases. They establish that the selected upstream code ran in this environment. They do not establish a one-to-one correspondence between tests and checks.
