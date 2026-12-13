# Capture a product release

The optional runner builds one editable [product package](../FORMAT.md) from the references supplied for one Mobbin platform and release. Use sources you are authorized to access. It works with a local OpenAI-compatible vision endpoint. Confirm your model service's retention settings before processing captures.

## Configure inference

```sh
export SPEC_INFERENCE_URL=http://127.0.0.1:8000/v1
cargo run --locked -- capture --help
```

Use `--base-url` for a single command. Otherwise the runner reads `SPEC_INFERENCE_URL`, the local file `data/inference-url.txt`, or the loopback default, in that order. Use a private IP address or localhost. The client rejects embedded credentials, query parameters and redirects. Model traffic bypasses environment proxies.

The default model ID is `deepseek-v4-flash`. Use `--model` to change it. Defaults are eight screen workers, an 8,192-token completion budget, `xhigh` reasoning and JSON responses. The prompt is embedded at compile time. Rebuild after editing it. Changes to the prompt, image guide, inference settings or known viewport dimensions invalidate affected checkpoints.

The [screen prompt](../prompts/screen.md) asks for visible evidence, concrete checks and open questions. The model receives one original screen, a grid when its viewport is known, and enlarged interaction targets when available. It processes each distinct screen once per uncached successful analysis. Transient failures and invalid responses can trigger up to three total attempts.

## Choose an input

For a supplied release inventory, save the JSON object under `data/` and run

```sh
cargo run --locked -- capture --inventory data/inventory.json
```

Use `--inventory -` to read stdin. An inventory has these fields.

| Field | Meaning |
|---|---|
| `listing` | Canonical Mobbin app listing URL for a single platform. |
| `release` | App version UUID. |
| `flows` | Array of unique flow UUIDs. |
| `screens` | Array of unique screen UUIDs including any outside flows. |
| `totals` | An object with reported `flows` and `screens` counts, or null for a sample. |

To sample explicit references, supply `--listing` and repeat `--flow` or `--screen` with IDs or links. Pin the app version with `--release`. A local ranked CSV can supply a sample through `--product NAME --platform web --csv PATH`.

For release enumeration through an authorized browser session, point the runner at a local Chromium debugging endpoint.

```sh
cargo run --locked -- capture --listing "$LISTING_URL" --browser-cdp http://127.0.0.1:9222
```

The browser must already be running with access to the listing. The runner reconciles the visible Flows and Screens tab totals. To run the [browser test](../src/capture/browser.rs), set `SPEC_TEST_CDP` to a local Chromium debugging URL and run `cargo test --locked --lib paginated_tabs -- --ignored`. The test uses a temporary tab with synthetic content.

For a cohort, create `inputs/index.json` inside its directory. Use an array with one entry per release containing `product`, `platform`, `release` and the inventory path `file` relative to that directory. Run `cargo run --locked -- batch data/my-cohort`. The batch retries failed releases once and records attempts in `batch-run.json`.

## Inspect the result

The printed directory contains `main.yaml`, its typed `main.md` peer and a platform file. Shared flows name observed tasks and visible endpoints. The platform file preserves each ordered visit, every distinct screen and each unresolved trigger. The runner never infers a sequence between independent screenshots. Verify the provisional purpose and feature grouping with the [authoring prompt](../prompts/product.md) before specifying policy, typed operations or cross-platform equivalence.

- `references.json` records stable IDs. `coverage.json` reports release totals, visits, recognized controls, unobserved gestures and open questions. `run-metrics.json` records timing, new and reused analyses and request counts.
- Output defaults to ignored `data/productfronts/`. The runner stores validated screen observations for resume. Raw images, grid views, crops, signed media URLs and model response envelopes stay in process memory. Inspect derived text for sensitive details before sharing.
- Exit 0 means both supplied release counts reconciled. Exit 3 means the supplied sample completed with unknown release totals. Exit 1 means enumeration, inference or validation failed. A complete inventory alone says nothing about product behavior outside those captures.

Use `cargo run --locked -- check PATH --pairs` to validate the published directory offline. Use the [audit prompt](../prompts/audit.md) to compare observed behavior with the flow's actual promises.
