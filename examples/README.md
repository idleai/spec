# Ten product specifications

Start with [Eventbrite](eventbrite/main.yaml). Follow `run-admission` from the organizer publishing an event to the attendee buying a ticket and the door team scanning it. In `check-in-ticket`, the staff scan the same ticket twice. The [model](eventbrite/model.yaml) connects the second scan's `already_used` error to the rule that a ticket admits its holder once.

| Product | Behavior to follow | Flows | Actions |
|---|---|---:|---:|
| [Airbnb Homes](airbnb/main.yaml) | A guest proposes new dates and the host decides whether to accept them. | 22 | [26](airbnb/model.yaml) |
| [Upwork](upwork/main.yaml) | A freelancer checks the boost cost and submits a proposal without a boost. | 14 | [10](upwork/model.yaml) |
| [Fresha](fresha/main.yaml) | Rescheduling preserves appointment notes and forms. | 14 | [10](fresha/model.yaml) |
| [Duolingo](duolingo/main.yaml) | A learner finishes a lesson and sees the XP earned. | 12 | [8](duolingo/model.yaml) |
| [Expedia](expedia/main.yaml) | A reward stays pending until the stay and posting window have passed. | 12 | [9](expedia/model.yaml) |
| [Booking.com](booking-com/main.yaml) | A traveler previews a room total before confirming the reservation. | 15 | [9](booking-com/model.yaml) |
| [IFTTT](ifttt/main.yaml) | Removing a service archives dependent Applets. | 13 | [15](ifttt/model.yaml) |
| [Wise](wise/main.yaml) | A sender can cancel a scheduled transfer before the cutoff. | 14 | [9](wise/model.yaml) |
| [Turo](turo/main.yaml) | The guest submits driver photos and the host verifies them. | 12 | [9](turo/model.yaml) |
| [Eventbrite](eventbrite/main.yaml) | A ticket admits its holder once. | 14 | [10](eventbrite/model.yaml) |

## Validate the specifications

From the repository root, check all ten packages or pass the directory of a single product.

```sh
cargo run --locked -- check examples
cargo run --locked -- check examples/eventbrite
```

## What the examples cover

The ten packages are independent interpretations of the products. Together, their `main.yaml` files describe 31 features, 142 shared flows and 138 checks. The `model.yaml` files define 115 typed actions along with data types, storage and supporting sources.

The [web](eventbrite/web.yaml) and [iOS](eventbrite/ios.yaml) files use compact versions of 99 traces. They retain every mapped step and all 63 action bindings across 240 screens. Screen names are descriptive, regions are simplified and each platform includes an illustrative inspection. A `sequence-only` transition records order when intermediate screens are omitted. Visit numbers refer to the compact trace.

The full research packages in `data/grammar-examples/` remain local. Validation requires no capture inventory, research files or inference service.
