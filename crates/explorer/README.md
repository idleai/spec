# spec-explorer

Explore a live product in Chromium or on a paired iOS device. The Rust runner gives DeepSeek a list of allowed actions, checks its choice against a fresh view, and records what changed. It can generate an idle-spec product or add a journey to an existing package.

Run from the repository root with Rust 1.89 or newer. If your default Cargo is older, select a compatible installed toolchain for this shell with `RUSTUP_TOOLCHAIN`.

The default model is `deepseek-v4-flash`. The default endpoint is `http://127.0.0.1:8000/v1`, which works with a local port forward. Override it with `--base-url`, `SPEC_INFERENCE_URL` or `data/inference-url.txt`, in that order. Only loopback and private IP endpoints are accepted. Use `--reasoning-effort xhigh` to enable extended reasoning on a compatible server.

```sh
cargo build --locked -p spec-explorer
target/debug/spec-explorer --help
```

## Offline task preflight

Validate a web task before starting a live run:

```sh
target/debug/spec-explorer check-task nested/board.yaml --planner ordered
target/debug/spec-explorer check-task nested/board.yaml --planner ordered --seed build/board
target/debug/spec-explorer check-task crates/explorer/examples/explore.yaml
```

`check-task` shares live web's parser, scope, seed, planner and budget validation.
The default planner is `inference`; a sibling plan never selects ordered mode automatically.
Only explicit `--planner ordered` reads `nested/board.plan.json`.
Use `--planner single-choice` for a goal task or `--planner discover` for an exact-link exploratory task.
Default budgets are 12 steps and 16 requests; discover applies the same 8/10 cap as live execution.
Use `--max-steps` (1..64) and `--max-requests` (1..128) for smaller or larger configured bounds as supported by the planner.

A valid task returns exit 0 with `Task valid: platform=web planner=ordered` (or the selected planner).
Invalid task/seed/plan combinations return nonzero with the fixed diagnostic `Task validation failed`.
Task contents, labels and input values are not printed.
The command reads local task, optional seed and ordered sibling files without constructing a model or driver or creating an archive.
It requires no URL, output path, endpoint, credentials, browser or iOS setup; live-only options are rejected.

Preflight checks static eligibility, including seed ownership and locks, rather than model availability or runtime control visibility and uniqueness.
It does not validate URLs, split-web export, output freshness, actual navigation, mutations or journey completion.
Files are read afresh; success does not lock them for a later run.
Published-parser compatibility remains a separate schema receipt, and `verify` remains the offline check of a captured archive with its original seed.

## iOS with Explorer

Use Xcode 27, an existing development signing team, a paired device with Developer Mode enabled and an installed app. Unlock the device and finish sign-in yourself. Use its hardware UDID so two phones with the same name cannot be confused. Set `IOS_UDID` and `DEVELOPMENT_TEAM` in your shell.

This opens Microsoft Planner and prints only its accessible tabs. Pass a task path to preview that task's controls. Both previews run locally without a model call or a tap.

```sh
xcrun xctrace list devices
target/debug/spec-explorer inspect-ios \
  --udid "$IOS_UDID" --team "$DEVELOPMENT_TEAM" \
  --bundle-id com.microsoft.PlannerMobile
```

Start on **Planner Hub** in the English app. The [exploration task](examples/planner-ios-explore.yaml) permits two tabs. A second run can [target the selected Assigned to me tab](examples/planner-ios.yaml) and add that flow to the first product.

```sh
target/debug/spec-explorer ios crates/explorer/examples/planner-ios-explore.yaml \
  --udid "$IOS_UDID" --team "$DEVELOPMENT_TEAM" --bundle-id com.microsoft.PlannerMobile \
  --max-steps 2 --out build/planner-browse

target/debug/spec-explorer ios crates/explorer/examples/planner-ios.yaml \
  --udid "$IOS_UDID" --team "$DEVELOPMENT_TEAM" --bundle-id com.microsoft.PlannerMobile \
  --seed build/planner-browse --out build/planner-assigned

target/debug/spec-explorer verify build/planner-assigned --seed build/planner-browse
cargo run --locked -p spec -- check build/planner-assigned
```

Xcode signs and installs a standalone [UI test runner](native/ExplorerUITests.swift). It activates the installed app by bundle ID. The app keeps its original signature and data. The signed runner can remain installed after a test. Build products are cached under `target/spec-explorer/ios` by source, device, team and Xcode version. Clear that cache if the signing profile expires.

To explore a specific plan, open it yourself first. Copy the [plan options task](examples/plan-options-ios.yaml) into `data/` and replace both occurrences of `Example plan` with the exact heading. Preview the copy with `inspect-ios`, then use `ios` with `--max-steps 2`. The task only permits opening and dismissing the menu. If several plans have the same name, verify the intended board yourself. A shared heading cannot establish which plan is open.

One XCTest stays alive for the whole loop. It accepts a single connection bound to the paired CoreDevice tunnel, verifies the session and filters accessibility snapshots on the phone. The client sends a position from the last snapshot for a tap or fill. The runner rechecks the app, alert state, snapshot, element identity, frame and hittability. It stops if a check fails. Native text entry is limited to empty, ordinary text and search fields. The driver stays within one app and works with accessible on-screen controls. It does not scroll or use image recognition.

## Web with Playwright

Use Node.js 20 or newer. Install the pinned web dependency and Chromium, then serve the [sample board](examples/board) on loopback.

```sh
(cd crates/explorer/web && npm ci && npx playwright install chromium)
python3 -m http.server 8765 --bind 127.0.0.1 --directory crates/explorer/examples/board
```

In another terminal, run the [goal](examples/goal.yaml) or substitute [exploration](examples/explore.yaml) or [field entry](examples/search.yaml). Choose a fresh output directory for each run.

```sh
target/debug/spec-explorer web crates/explorer/examples/goal.yaml \
  --url http://127.0.0.1:8765 --out build/board
target/debug/spec-explorer verify build/board
```

To use a locally installed browser, set `SPEC_EXPLORER_BROWSER_CHANNEL` to `msedge` or `chrome`. Add `--headed` for a visible window. Playwright still creates a fresh temporary context for each run.

For a signed-in product, use `--sign-in` and the actual app URL. Sign in in the temporary browser, return to the starting origin and press Enter in the terminal. The driver then acts in the original tab and blocks navigation to other origins. It discards the browser context after the run. [Planner on the web](examples/planner.yaml) assumes the English **Private tasks** view. The web and iOS examples use the same flow ID for assigned tasks.

## Review screenshots alongside the spec

Add `--screenshots` to a `web` or `ios` run to record the starting screen and each settled visit. Open the resulting `review.html` in a browser. It works offline. The PNGs stay local and the model still receives only the scoped text. Recording is off by default. Earlier text-only runs need a fresh visit to capture images.

With the sample board running, try two journeys and combine their screenshots.

```sh
target/debug/spec-explorer web crates/explorer/examples/goal.yaml \
  --url http://127.0.0.1:8765 --screenshots --out build/board-first
target/debug/spec-explorer web crates/explorer/examples/search.yaml \
  --url http://127.0.0.1:8765 --screenshots --out build/board-search
target/debug/spec-explorer review build/board-first build/board-search \
  --out build/board-review
```

- Use the platform filter or search for a flow or control. **All screenshots** groups images by feature. Hide starting screens to scan the results. Choose **Flow** for the sequence, **Grid** for an overview or **Focus** for one screenshot with its spec. The arrow keys step through the journey. Select a screenshot again to enlarge it. The green marker shows the center of the control used to reach the next view, when available. Playwright can scroll that control into view before recording the source image.
- To compare recordings with a reviewed product, add `--spec path/to/product` to `review`. Put the new output directory directly inside that product to include a relative link back to `main.yaml`. Explorer shows related stories and checks from matching traces. For changed observations it only associates a uniquely matching control name and role within the same platform and trace. Related checks don't change the product. A shared goal can also link to its result on the other platform.
- Keep the review folder together. It contains `review.html`, `visuals.json`, `screenshots/` and `observations/`. Archive and review folders can be combined for the same product. Each retained seed journey keeps its captures. Partial runs and drift are labeled separately. Use `verify` on each source archive to replay it and check the image hashes and manifest. The HTML can be regenerated using `review`.
- Some signed-in browsers expose native popup menus as accessibility controls outside the captured window. An imported web visit with only menu items or options after a click can declare `"omitted": "native-menu"` with a null image hash and no marker. The flow lists those controls as text. The screenshot browser and image totals exclude that visit.

**Treat images as private.** The viewport can show content outside the task's text filters, including names, recent activity and reflected input. Review the images before sharing a folder. Web capture starts after the manual sign-in handoff and masks filled text fields, editable regions and iframes. The native runner checks before and after capture. It withholds an image if it detects a keyboard, a text, secure or search field, or a multiline text view. The corresponding visit stays in the sequence. These safeguards cannot catch every kind of sensitive content. Use synthetic inputs and a suitable account.

## Define what the model can do

- `product` is the product name. `role`, `feature` and `flow` are IDs. With a seed, the product and role must match.
- `allow` maps each interactive role to the exact accessible names the model may choose. `observe` adds names it can see. Prefer explicit names on a live account. A `'*'` permits every label for that role and may include private content or actions that change data.
- Use `button`, `link`, `tab`, `menuitem`, `checkbox`, `radio`, `switch`, `option`, `textbox` and `searchbox` for actions. Native tab bars and segmented controls expose tabs. Headings, text and other observed labels can distinguish views.
- Repeated labels are ineligible by default. For a read-only iOS journey where any matching row will do, set `ios_occurrence: {role: button, label: Plan, index: 1}` and explicitly allow that label. The runner exposes just the specified visible match in accessibility order and rechecks its frame and identifier before tapping. Positions can change when the list refreshes. Only use this with buttons, links or options where the particular record does not matter.
- For a specific record, use `ios_named: {role: button, label: Plan, name: Example plan}` and `allow: {button: [Example plan]}`. The runner checks for an exact title, identifier, value or direct static text child on a control with the generic label. It rechecks the match on the phone before tapping. This mode excludes wildcard and positional fallback. Choose a name you can share with the model and save in the archive.
- Set `require_start: {role: heading, label: Example plan}` and include the heading under `observe` to require that view before the first interaction. The runner checks again if the screen refreshes while the model decides. Use explicit action lists to bound the rest of the journey.
- The driver waits for two matching observations after each action. If the controls keep changing through the timeout, the run stops with an error. Narrow the scope to omit changing labels such as a live timer.
- `inputs` maps field labels to test strings. Use synthetic values. The model can select a field, but the driver supplies its text. Never put credentials or sensitive data in a task.
- Set `goal` for a directed journey. With `expect`, specify a role, label and optional state such as `selected`. A match must follow an interaction. If the expected state is already visible at the start, the run is partial. When an interaction leaves no available control and the result is still pending, Explorer uses one remaining step to wait without calling the model again.
- Omit `goal` and `expect` to explore. The loop prefers new controls and can follow observed tab or link routes back to unexplored choices. Without `expect` a fresh review selects numbered changes from the journey. The compiler writes observed checks from these records.
- `--max-steps` bounds decisions that advance the session, including waits. `--max-requests` includes review and invalid choices. Defaults are 12 and 16.

The model sees the scoped labels, states, goal and interaction history. The archive contains the task with blank input values, filtered observations and model replies. The driver excludes field values, exact input echoes, labels containing `@` and labels containing URL schemes. These filters cannot recognize every kind of sensitive text. Review the scope before using a real account. XCTest is configured to discard attachments. Its result bundle lives in a temporary directory during the run.

## Reconcile and replay

`--seed` accepts a product YAML file or package directory. Use optional `anchors` to map existing step IDs to ordered observations, for example `anchors: {open: {role: tab, label: Assigned to me, state: selected}}`. Locked products, features and flows are protected. Authored steps and actions stay intact. The compiler withholds new flow checks if they would become implicit checks on existing API actions.

The output includes `run.json`, `report.json` and content-addressed records under `observations/`. A completed journey produces a validated `main.yaml` with screens, visits and checks. When the same platform and flow already have a different recorded journey, the runner reports drift and keeps the seed intact. Incomplete runs also preserve the seed. Exit status 3 means partial coverage or drift.

The report describes one run. The product includes all retained journeys from its seed. A displayed option establishes its presence only. An observed check must refer to a recorded change. The review sees up to eight changes per visit, with state changes first and repeated text children omitted when their control already supplies the label.

`verify` uses the archived decisions and observations to repeat the policy offline. It needs the original seed. It compares the spec, report, run and observation records byte for byte, checks the visual manifest and image hashes, and checks that the viewer exists. The HTML presentation can change between versions. New archives record the policy version. Older versions keep their original review order and wait behavior on replay. Use the original code revision if a prompt or navigation change causes a request hash mismatch.

## Tests

The regular tests use scripted observations and model decisions. The optional integration tests exercise the synthetic board on loopback and the offline viewer in Chromium using Playwright. Neither command needs an inference service or a phone.

```sh
cargo test --locked -p spec-explorer
cargo test --locked -p spec-explorer -- --include-ignored
```

## Parent-owned web fixtures

A local fixture can retain ownership of its browser page and exchange the existing web driver protocol with Explorer over UTF-8 JSON Lines:

```sh
target/debug/spec-explorer web task.yaml --url http://127.0.0.1:8765/ \
  --driver-stdio --planner single-choice --out /tmp/new-explorer-run
```

With `--driver-stdio`, stdout contains only requests and stdin accepts one reply per request.
Flush each reply; package summaries and viewer paths go to stderr.
The fixture must drain stderr concurrently, bound request size and run duration, and terminate/reap Explorer on timeout or protocol violation.
The fixture owns browser cleanup; Explorer sends no browser-close operation.
This option conflicts with `--headed` and `--sign-in` and retains credential-free HTTP(S) URL validation.
Default Node/Playwright behavior is unchanged when the option is omitted.

The request operations are `open`, `observe`, `perform`, `reveal`, and optional `screenshot`.
An `open` request includes `url`, `headed:false`, `signIn:false`, task `allow` and `observe` scopes, and the requested `screenshots` flag.
A successful reply is `{"ok":true}`; `observe` adds actual DOM-backed `nodes` containing `role`, `label`, and optional `states`.
A `perform` request carries a `node` and null or string `input`; `reveal` carries a node and must only scroll.
Screenshot replies retain the existing `picture` envelope with base64 `png` and `points`.
Unsupported requests or rejected checks must return `{"ok":false}` without exception text or private page data.
Responses must end in a newline and fit the existing bounded web response limits (4,000,001 bytes for nonimage messages).
EOF, invalid JSON, oversized responses and failed replies terminate the run without browser fallback.

The fixture is trusted local code and must independently enforce the agreed scope, origin, exact unique accessible names, freshness, visibility, enabled state, and field/input restrictions.
Rust Live checks remain enabled as a second policy boundary.
Use scoped safe test data and disable screenshots unless the fixture can return properly masked images.
Archive replay proves internal consistency rather than independently proving the fixture's observations.

The default planner remains inference.
`--planner single-choice` requires both task `goal` and exact `expect`, rejects explicit `--base-url`, `--model`, and `--reasoning-effort`, and never constructs the inference client or reads its configuration.
It accepts exactly one eligible click/fill choice and fails closed on ambiguity.
Normal action/request budgets and observation-based completion still apply.
Archives record `single-choice`, zero token counts and exact request hashes; `verify` replays them offline with the existing tamper checks.

## Modular web output

Use `--split-web` to preserve a simple web package as three files in a fresh output directory:

```sh
target/debug/spec-explorer web task.yaml --url http://127.0.0.1:8765/ \
  --seed /path/to/product/main.yaml --split-web --out /tmp/new-modular-run
target/debug/spec-explorer verify /tmp/new-modular-run \
  --seed /path/to/product/main.yaml --split-web
```

The seed must use sibling `model: {file: model.yaml}` and `platforms.web.file: web.yaml`, with web as its only platform. Inline/file hybrids, alternative filenames, nested references and symlinked seed files are rejected. The output must be outside the seed directory and cannot follow symlinks. Verification also rejects symlinks anywhere inside the archive. Keep the original seed unchanged for replay; both commands require `--split-web`. Existing output and verification remain inline unless selected explicitly.

The generated `main.yaml`, `model.yaml` and `web.yaml` must resolve to exactly the reconciled product state, including authored checks, types and platform metadata. The seed is never edited. Existing content-addressed observations are retained. When reconciliation has no product, none of the three product files is emitted. An incomplete seeded journey retains the original seed product, following the existing publication policy. Generated observations still need human review before adoption into an authored package.

Split reports add `artifact_format: split-web-v1` and `artifact_sha256` for the three files. Their `package_sha256` hashes files in fixed order `main.yaml`, `model.yaml`, `web.yaml`: for each file concatenate its filename length as an unsigned 64-bit big-endian integer, filename UTF-8 bytes, file byte length in the same integer format, and exact file bytes. Inline reports retain the original hash of `main.yaml` bytes. Offline verification checks every generated file and the report byte for byte; changing any file, the seed or the selected output mode fails verification.

### Ordered read-only journeys

Use `web task.yaml --url http://127.0.0.1:8765/ --planner ordered --out archive` for a reviewed sequence without inference.
The ordered planner supports `--driver-stdio` and `--split-web` with the same driver and seed contracts as single-choice.
Do not pass inference options (`--base-url`, `--model`, or `--reasoning-effort`).

```yaml
product: Board
role: member
feature: tasks
flow: inspect-panel
goal: Open the panel through the list.
expect: {role: dialog, label: Panel}
allow:
  link: [List]
  button: [Open]
observe:
  heading: [List]
  dialog: [Panel]
```

Save the reviewed sequence next to `task.yaml` as `task.plan.json`:

```json
[
  {
    "action": {"role": "link", "label": "List"},
    "after": {"role": "heading", "label": "List"}
  },
  {
    "action": {"role": "button", "label": "Open"},
    "after": {"role": "dialog", "label": "Panel"}
  }
]
```

Only explicit `--planner ordered` reads the exact sibling derived with `with_extension("plan.json")`.
For example, `nested/board.yaml` uses `nested/board.plan.json`.
Other planners and `inspect-ios` ignore the sibling entirely, including malformed or unreadable files.
All live task YAML rejects an embedded `plan` key, including null, with a migration diagnostic directing it to the sibling.
The JSON must be a complete UTF-8 array of objects, with object actions/results, no duplicate or unknown fields, and at most 256 KiB.
Missing or nonregular files, trailing content, comments and invalid plans fail before driver startup.
The file is read once into the run; it grants no additional task scope.

A plan contains 1..64 distinct exact button/link actions, each explicitly allowed, with an in-scope `after` condition.
The last `after` must equal `expect`; `goal` and `expect` are required.
Inputs, action state predicates, iOS aliases, wildcard scopes and unknown plan fields are rejected.
The entire plan must fit both configured action and request budgets before the driver opens.
The sibling only applies to ordered mode; its presence never selects that planner.

Only the next action enters the decision menu; persistent earlier and future controls remain in the actual observation.
The next control must be unique and enabled, and each click must be followed by exactly one matching result identity satisfying its condition.
A missing result fails without retrying the click.
Freshness-only visits do not complete steps.
An initially visible terminal result stops without a click or acceptance, and an early result cannot match until every step completes with an attributed terminal fact.

Ordered archives record policy `v4`, model `ordered`, disabled effort and zero inference tokens.
Their request hashes include the plan and completed progress.
Offline `verify` reconstructs progress and validates the sequence, intermediate evidence and deterministic replies.
The full plan remains embedded in `run.json`; verify never needs the original YAML or sibling, and older V4 archives retain their hashes.
Legacy tasks omit `plan` from serialization and keep the V1–V3 replay/request contracts; the default policy remains V3.

### Bounded discovery

Use `web goal.yaml --url http://127.0.0.1:8765/ --planner discover --out archive` for model-free exploration of an exact set of links.
The filename can be `goal.yaml`, but the task must omit `goal`, `expect` and `plan`:

```yaml
product: Board
role: member
feature: routes
flow: discovery
allow:
  link: [List, Activity]
observe:
  heading: [List, Activity]
```

Discovery rejects inference options, wildcard scopes, non-link actions, inputs and iOS aliases before opening the driver.
It makes no inference connection and records policy `v5`, model `discover`, disabled effort and zero tokens.
`--driver-stdio` and `--split-web` use the existing transport and publication contracts.
Action/request budgets are capped at 8/10 respectively, including the reserved review request; smaller explicit limits remain effective.

The first eligible item in the existing traversal menu wins ties in observed node order.
The traversal prioritizes newly revealed controls, then untried controls and then known link edges leading back to untried choices.
YAML authorization order does not set traversal order, and persistent controls remain visible in observations.
Missing, disabled or ambiguous controls are never eligible.

Review selects the first fact for each of up to eight distinct eligible observed outcomes (role, label and effect), preserving chronology and original fact numbers.
Titles list distinct complete observed labels; labels that would exceed the short-title bound use a whole-word outcome-count summary instead.
No changed facts means no publication candidate.
A budget limit describes partial discovery, never a promise of route coverage or goal completion.
Offline verify recomputes deterministic navigation and review answers as well as the usual request hashes and evidence.
V1–V4 retain their request material and serialization, and default inference behavior remains V3.
