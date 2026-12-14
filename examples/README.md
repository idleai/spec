# Ten product specifications

Start with [Eventbrite](eventbrite/main.md). The organizer publishes an event, the attendee buys a ticket and the door team scans it twice. Follow the order and ticket IDs through the [first case](eventbrite/examples.yaml), then read [the adapter](eventbrite/adapter.mjs) to see why the second scan fails.

| Product | Behavior to follow | Flows | Cases |
|---|---|---:|---:|
| [Airbnb Homes](airbnb/main.md) · [YAML](airbnb/main.yaml) | A guest proposes new dates and the host decides whether to accept them. | 22 | [30](airbnb/examples.yaml) |
| [Upwork](upwork/main.md) · [YAML](upwork/main.yaml) | A freelancer submits a proposal and spends Connects on a boost. | 14 | [8](upwork/examples.yaml) |
| [Fresha](fresha/main.md) · [YAML](fresha/main.yaml) | Rescheduling preserves appointment notes and forms. | 14 | [8](fresha/examples.yaml) |
| [Duolingo](duolingo/main.md) · [YAML](duolingo/main.yaml) | Repeating a lesson completion awards XP once. | 12 | [7](duolingo/examples.yaml) |
| [Expedia](expedia/main.md) · [YAML](expedia/main.yaml) | A reward stays pending until the stay and posting window have passed. | 12 | [7](expedia/examples.yaml) |
| [Booking.com](booking-com/main.md) · [YAML](booking-com/main.yaml) | A traveler previews a room total before confirming the reservation. | 15 | [7](booking-com/examples.yaml) |
| [IFTTT](ifttt/main.md) · [YAML](ifttt/main.yaml) | Removing a service archives dependent Applets. | 13 | [10](ifttt/examples.yaml) |
| [Wise](wise/main.md) · [YAML](wise/main.yaml) | A scheduled transfer stays scheduled after the cancellation cutoff. | 14 | [8](wise/examples.yaml) |
| [Turo](turo/main.md) · [YAML](turo/main.yaml) | The guest submits driver photos and the host verifies them. | 12 | [9](turo/examples.yaml) |
| [Eventbrite](eventbrite/main.md) · [YAML](eventbrite/main.yaml) | A ticket admits its holder once. | 14 | [6](eventbrite/examples.yaml) |

## Run a product

From the repository root, choose a new output directory. Each adapter uses Node.js 18 or later and the acceptance harness in the projected starter.

```sh
cargo run --locked -- check --pairs
cargo run --locked -- project examples/eventbrite/main.yaml --out build/eventbrite
node examples/eventbrite/adapter.mjs build/eventbrite
```

To run all 100 cases in a temporary directory, use this loop from the same location.

```sh
(
  set -eu
  out=$(mktemp -d)
  for entry in examples/*/main.yaml; do
    product=$(dirname "$entry")
    starter="$out/$(basename "$product")"
    cargo run --locked --quiet -- project "$entry" --out "$starter"
    node "$product/adapter.mjs" "$starter"
  done
)
```

## What the examples cover

The ten packages contain 31 features, 142 shared flows and 115 typed actions. Each `main.md` and `main.yaml` pair describes the same product. The model defines types, actions, storage and supporting sources. The cases use local fixtures. The adapters illustrate the modeled behavior and make no calls to live providers. The examples are independent interpretations of the products.

The [web](eventbrite/web.yaml) and [iOS](eventbrite/ios.yaml) files use compact versions of 99 traces. They retain every mapped step and all 63 action bindings across 240 screens. Screen names are descriptive, regions are simplified and each platform includes an illustrative inspection. A `sequence-only` transition records order when intermediate screens are omitted. Visit numbers refer to the compact trace.

The full research packages in `data/grammar-examples/` remain local. Running the examples requires no capture inventory, research files or inference service.
