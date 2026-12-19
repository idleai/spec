# 15 product specifications

All examples share the same structure of product, feature, flow and action. The [ten visual products](#visual-products) add web and iOS screens. The [five non-visual products](#non-visual-products) describe behavior through commands, queries and their outcomes.

## Visual products

Start with [Eventbrite](eventbrite/main.yaml). Follow `run-admission` from the organizer publishing an event to the attendee buying a ticket and the door team scanning it. In `check-in-ticket`, staff scan the same ticket twice. The flow’s `scanTicket` action lists `allow: [staff]` and connects the second scan’s `already_used` error to the rule that a ticket admits its holder once.

| Product | Behavior to follow | Flows | Actions | Model |
|---|---|---:|---:|---|
| [Airbnb Homes](airbnb/main.yaml) | A guest proposes new dates and the host decides whether to accept them. | 22 | 26 | [Model](airbnb/model.yaml) |
| [Upwork](upwork/main.yaml) | A freelancer checks the boost cost and submits a proposal without a boost. | 14 | 10 | [Model](upwork/model.yaml) |
| [Fresha](fresha/main.yaml) | Rescheduling preserves appointment notes and forms. | 14 | 10 | [Model](fresha/model.yaml) |
| [Duolingo](duolingo/main.yaml) | A learner finishes a lesson and sees the XP earned. | 12 | 8 | [Model](duolingo/model.yaml) |
| [Expedia](expedia/main.yaml) | A reward stays pending until the stay and posting window have passed. | 12 | 9 | [Model](expedia/model.yaml) |
| [Booking.com](booking-com/main.yaml) | A traveler previews a room total before confirming the reservation. | 15 | 9 | [Model](booking-com/model.yaml) |
| [IFTTT](ifttt/main.yaml) | Removing a service archives dependent Applets. | 13 | 15 | [Model](ifttt/model.yaml) |
| [Wise](wise/main.yaml) | A sender can cancel a scheduled transfer before the cutoff. | 14 | 9 | [Model](wise/model.yaml) |
| [Turo](turo/main.yaml) | The guest submits driver photos and the host verifies them. | 12 | 9 | [Model](turo/model.yaml) |
| [Eventbrite](eventbrite/main.yaml) | A ticket admits its holder once. | 14 | 10 | [Model](eventbrite/model.yaml) |

## Non-visual products

Open the [workspace of five products](open-source.yaml). The [reconciliation report](reconciliation/README.md) traces 45 model proposals to the reviewed behavior in these examples. It also explains how to replay both runs offline. The table counts each check once at its declaration.

Start with [Docker Compose](docker-compose/main.yaml). Follow `bring-up-stack` from project validation to the database health check and a one-off migration. Compare the [maintainer’s explanation](https://github.com/docker/compose/issues/11474#issuecomment-3372346286) of when to stop waiting with the [three health outcomes in the tests](https://github.com/docker/compose/blob/7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5/pkg/compose/dependency_wait_test.go#L845-L868).

| Product | Where to start | Features | Flows | Actions | Checks | Model and issue history |
|---|---|---:|---:|---:|---:|---|
| [Docker Compose](docker-compose/main.yaml) | `test-release` follows a short-lived container from startup through exit reporting and teardown. | 13 | 92 | 117 | 184 | [Model](docker-compose/model.yaml) · [#9778](https://github.com/docker/compose/issues/9778) |
| [Redis](redis/main.yaml) | `retain-until-acked` and `ack-deleted-payload` separate the lifetime of a message from each group’s pending delivery. | 14 | 113 | 88 | 127 | [Model](redis/model.yaml) · [#6399](https://github.com/redis/redis/issues/6399) |
| [pandas](pandas/main.yaml) | `reject-duplicate-account` rejects duplicate customer keys and retries with a corrected table. | 12 | 118 | 83 | 114 | [Model](pandas/model.yaml) · [#22491](https://github.com/pandas-dev/pandas/issues/22491) |
| [Kubernetes](kubernetes/main.yaml) | `publish-and-drain` follows a Pod that is terminating and still serving while its endpoint becomes unready. | 14 | 108 | 87 | 111 | [Model](kubernetes/model.yaml) · [#121209](https://github.com/kubernetes/kubernetes/issues/121209) |
| [GitHub Actions runner](github-actions-runner/main.yaml) | `ephemeral-job` follows session creation, job acquisition, renewal, completion and cleanup. | 14 | 113 | 84 | 116 | [Model](github-actions-runner/model.yaml) · [#510](https://github.com/actions/runner/issues/510) |

Each `model.yaml` uses `sources` and `supports` to link outcomes to documentation, code or tests. The `notes.history` entries connect 30 issue discussions and two additional pull requests to specific flows and findings. `notes.revision` identifies the checkout. These notes are a convention for these five examples. Action names and types are our interpretation of the behavior.

The [Phase 1–3 comparison](PHASES.md) separates the reviewed workflows from the expanded interface inventories, compares both to the [baseline](ANALYSIS.md) and reports what ran upstream. Each `coverage.tsv` lists every inventoried name, its group, argument names and any related behavioral checks. [Generate the five expanded packages](PHASES.md#reproduce-the-study) to inspect the complete typed interfaces alongside the workflows.

## Validate the specifications

From the repository root, check all 15 packages or pass the directory of a single product.

```sh
cargo run --locked -- check examples
cargo run --locked -- check examples/eventbrite
cargo run --locked -- check examples/docker-compose
```

## What the examples cover

Together, the 15 packages describe 98 features, 672 flows, 572 typed actions and 763 checks. Each action’s `allow` list reflects the roles performing it across the written flows. The `model.yaml` files define shared types, storage, services, context and supporting sources as needed.

The ten visual products’ [web](eventbrite/web.yaml) and [iOS](eventbrite/ios.yaml) files use compact versions of 99 traces. They retain every mapped step and all 63 action bindings across 240 screens. Screen names are descriptive, regions are simplified and each platform includes an illustrative inspection. A `sequence-only` transition records order when intermediate screens are omitted. Visit numbers refer to the compact trace.

The full research packages in `data/grammar-examples/` remain local. Validation requires no capture inventory, research files or inference service.
