# spec-mobbin

Capture an authorized Mobbin web or iOS release and turn it into a product package validated by [spec](../../README.md).

The compiler, tutorial and example packages work independently of capture. To use this optional tool you need access to the referenced pages and images, your own inventory, and an OpenAI-compatible vision endpoint on loopback or a private IP address. The repository contains no release inventory, ranked CSV or captured product packages.

Run from the repository root. First inspect the CLI without contacting an external service.

```sh
cargo run --locked -p spec-mobbin -- capture --help
cargo run --locked -p spec-mobbin -- batch --help
```

For a live capture, set `SPEC_INFERENCE_URL` to the endpoint’s base URL. Choose one command and substitute your own input path. The CLI requests `deepseek-v4-flash` by default. Use `--model` to select the vision model served by your endpoint.

```sh
export SPEC_INFERENCE_URL=http://127.0.0.1:8000/v1
cargo run --locked -p spec-mobbin -- capture --inventory data/inventory.json
cargo run --locked -p spec-mobbin -- batch data/cohort
```

- `capture` reads a [JSON inventory](src/inventory.rs) with a `listing` URL, a `release` UUID, UUID arrays named `flows` and `screens`, and `totals`. Include at least one screen. Each list must contain distinct IDs. Set `totals` to the matching counts (for example `{"flows":2,"screens":3}`) or `null` for partial coverage.
- `batch` reads `inputs/index.json` in the cohort directory. Each array entry specifies `product`, `platform`, `release` and an inventory `file` relative to that directory. Failed releases get one retry. Results go to `batch-run.json`.

The runner sends screen images to the configured endpoint and keeps the images in memory. It saves `main.yaml`, platform YAML, observations and reference IDs under `data/productfronts/` by default. Keep inventories, cohort folders and generated outputs under the ignored `data/` directory. Exit code `3` indicates partial coverage.

Run `cargo test --locked -p spec-mobbin` for the local tests. The [pagination test](src/browser.rs) uses a synthetic page and is skipped by default. To include it, start a local Chromium debugging session with fonts available and set `SPEC_TEST_CDP` to its debugger URL.

```sh
cargo test --locked -p spec-mobbin --lib browser::tests::paginated_tabs -- --ignored --exact
```
