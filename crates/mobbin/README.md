# spec-mobbin

Capture an authorized Mobbin web or iOS release and turn it into a product package validated by [spec](../../README.md).

From the repository root, point `SPEC_INFERENCE_URL` at a local OpenAI-compatible vision endpoint. Choose one command and supply your own input path.

```sh
export SPEC_INFERENCE_URL=http://127.0.0.1:8000/v1
cargo run --locked -p spec-mobbin -- capture --inventory data/inventory.json
cargo run --locked -p spec-mobbin -- batch data/cohort
```

- `capture` reads a [JSON inventory](src/inventory.rs) with a `listing` URL, a `release` UUID, UUID arrays named `flows` and `screens`, and `totals`. Set `totals` to the matching counts (e.g. `{"flows":2,"screens":3}`) or `null` for partial coverage.
- `batch` reads `inputs/index.json` in the cohort directory. Each array entry specifies `product`, `platform`, `release` and an inventory `file` relative to that directory. Failed releases get one retry. Results go to `batch-run.json`.

The runner saves `main.yaml`, platform YAML, observations and reference IDs under `data/productfronts/`. It keeps screenshots in memory. Exit code `3` indicates partial coverage.

Run `cargo test --locked -p spec-mobbin` for local tests. The [pagination test](src/browser.rs) is skipped by default and requires `SPEC_TEST_CDP` pointing to a local Chromium debugger.
