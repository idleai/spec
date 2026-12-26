# Product specification

Start with the [hands-on tutorial](tutorial/README.md) to write a spec from scratch. For a quick review, use the [drafting checklist](README.md#checklist-for-drafting-a-new-spec) or open [the finished Matchday spec](tutorial/matchday/main.yaml).

[CDDL with examples](schema/spec.cddl) · [Swift-style grammar](schema/spec.grammar) · [JSON Schema](schema/spec.schema.json)

## Format version

The required top-level `format` identifies the grammar version and the kind of document. Use the exact value for each file.

| Document | Header | Example |
|---|---|---|
| Product or self-contained export | `format: idle-spec/0.1.2/product` | [Matchday](tutorial/matchday/main.yaml) |
| Workspace manifest | `format: idle-spec/0.1.2/workspace` | [Matchday workspace](tutorial/workspace.yaml) |
| Shared module | `format: idle-spec/0.1.2/module` | [Matchday terminal](tutorial/cli.yaml) |

The 0.1.2 compiler also accepts the three corresponding `idle-spec/0.1.1/…` headers. You can upgrade files independently. Portable exports keep the product's header. Use 0.1.2 for new files and upgrade your validator before adding `cli`.

An optional top-level `version` is the author's release label for that spec. Use a nonblank, single-line string such as `"1.4.0-rc.2"` or `"2026.12"`. Quote numeric labels. The compiler preserves the exact string. Each product owns its version independently of the workspace, its modules and the optional integer `product.revision`.

Model and platform files inherit the product format. With `model: {file: model.yaml}`, put `action_templates` beside `types` in that file.

## Entry

| In `main.yaml` | What to write |
|---|---|
| `format` | `idle-spec/0.1.2/product` |
| `version` | Optional release label for the spec. |
| `product` | A `name`, a `purpose` and at least one role in `roles`. |
| `features` | At least one feature. Each needs a `goal` and at least one of `flows`, `uses` or [`links`](#links). |
| `apis` | Optional [shared HTTP operations and API versions](#api-operations). |
| `cli` | Optional [command-line interfaces](#command-line-interfaces) keyed by executable name. |
| `model` | Optional [types, action templates, storage, services, context, sources and notes](#shared-model), inline or in a file. |
| `platforms` | Optional [screen and navigation mappings](#platform-mapping) for each platform. |

Use one YAML document per file and unique string keys. A flow ID must be unique across the product. The same rule applies separately to action IDs and check IDs. Step IDs only need to be unique within their flow.

### Human notes and locks

Only a product, feature, flow, action template or screen can carry these two optional fields. Omit both by default.

- `note` holds human-written text. The [reconciler](crates/reconciler/README.md#reviewing-a-result) preserves it and keeps it out of inference. The rest of the declaration can still change.
- `lock: true` freezes the declaration and everything nested inside it during reconciliation. A locked feature keeps its goal, flows, steps, actions and checks. It cannot gain or lose children. A screen lock covers its regions, controls, checks and bindings. Set `product.lock` to freeze the whole package.

Locks follow ownership. A reference through `uses`, `use`, `perform`, `extends` or `with` leaves the referenced declaration independently editable. To unlock, remove the flag or set it to `false` where you set it. A child cannot override an ancestor’s lock.

## Roles

Define each role once in `product.roles`. A role can represent a person, team or system. Steps inherit the flow’s `as` unless they specify their own role.

## Flows and steps

A flow needs `as`, a `story` and at least one step or check. This excerpt from [Daydesk’s `book-desk` flow](tests/fixtures/desk-booking/main.yaml) shows a sentence, an action call and a flow call.

```yaml
as: member
story: Choose a desk for a day and check the reservation on my phone.
steps:
  - choose: Select a desk and an office date.
  - confirm:
      perform: reserveDesk
      intent: Confirm the desk and receive a booking reference.
  - verify:
      use: read-booking
      when: The booking succeeded.
```

Give each step one ID. A structured step can describe an `intent` on its own or call an action with `perform` or a flow with `use`. Both calls accept optional `intent`, `inputs` and `expect`. Use `when` to describe a condition in words. The compiler does not evaluate it.

Use `uses` on a feature to list flows declared elsewhere. Membership leaves each flow’s original checks and roles in place. A step with `use` calls the flow and can consume its exported result. Flow calls cannot form cycles.

## Actions

Declare an action once under a flow’s `actions`. Other flows can call it by ID. Every action needs a `kind` and a `result`, declared locally or inherited through `extends`.

| Field | Daydesk’s `reserveDesk` | Meaning |
|---|---|---|
| `kind` | `command` | A command can change data. A query reads it. |
| `result` | `Booking` | The type returned. |
| `inputs` | `{desk: Id, day: Day}` | Each input and its type. |
| `allow` | `[member]` | Roles allowed to perform the action. |
| `errors` | `{occupied: conflict}` | Each error maps to a check that applies to the action. |
| `changes` | `Booking.status` goes from `null` to `confirmed`. | What the command changes. Use `from: null` for creation. |

The compiler checks each `perform` step against `allow` when present. The application enforces permissions at runtime. A flow or action can name a `service` declared in `model.services`.

### Action templates

Use `model.types` to describe values and `model.action_templates` to share fields and rules across actions. Only actions and other action templates can use `extends` and `with`. A flow declares its own inputs and errors. Its steps call concrete actions with `perform` or other flows with `use`.

- `extends` selects one parent template. It can supply any of the shared fields, including `kind`, `result`, `service` and `allow`.
- `with` adds one or more templates that supply only inputs, checks and errors. This restriction includes fields they inherit.

In the [Redis example](tools/reuse/redis/main.yaml), three queries share a type guard. Only the two measurements return zero for an absent key.

```text
# Inside model.yaml
action_templates:
  arrayRead:
    kind: query
    allow: [client]
    inputs: {key: Key}
  arrayMeasure:
    extends: arrayRead
    result: Count
    checks:
      absent-count: Return zero when the key is absent.
  indexed:
    inputs: {index: Index}

# Inside a flow
actions:
  ARCOUNT: {extends: arrayMeasure}
  ARGET: {extends: arrayRead, with: [indexed], result: Value}
```

The compiler resolves the parent, then the templates in `with` in order, then local fields. A template can be partial. Every concrete action must end up with a kind and result. Inputs and errors merge by name. Repeated assignments must agree, including role lists. Cycles, unresolved references and conflicting values fail compilation. For an exception, inherit only the fields that still apply. Keep ordered changes on concrete commands.

Each template check has a product-wide ID. It applies to every action that inherits it, even when the action uses `checks: []` to drop flow defaults. Multiple paths to the same check add it once. A step that performs the action can select the inherited check. The source export keeps the references. The action index and flow view expose the resolved fields.

## Checks

Declare a rule as a sentence or a mapping with an `expect` sentence and optional `when`, `basis`, `metric` and `links`. The compiler records conditions and metrics without evaluating them. On a [call](#2-select-an-outcome-per-call), `expect` selects an outcome for that one step.

| Declare a check on | Where it applies |
|---|---|
| Product | Every feature, flow and action. |
| Feature | Flows declared in that feature and their actions. |
| Flow | The flow and, by default, all its actions. |
| Action template | Each action that selects it through `extends` or `with`, including indirectly. |

An action’s `checks` list replaces the default flow checks. It can select IDs from anywhere in the product. With `checks: []`, the action drops the flow defaults and keeps checks inherited from the product, feature and action templates. Calling the action elsewhere leaves its checks unchanged.

Set `basis` to `observed` for something you saw, `proposed` for a design choice or `documented` for a published rule. A documented check needs a source in `model.sources` with a `title`, a `url` and the check ID in `supports`. Omit the source’s own `basis` or set it to `documented`.

## Links

Put a nonempty list of `links` on the declaration the reader will look at. A feature can start with just a `goal` and `links`. Matchday links the whole feature to a canvas and an issue. [Finished example](tutorial/matchday/main.yaml)

```yaml
links:
  - title: Reconnect journey
    url: https://design.example/matchday#reconnect
  - https://issues.example/MD-43
```

All four forms accept HTTP and HTTPS URLs as well as paths relative to the YAML file containing the link.

| Entry | Use |
|---|---|
| `screens/match.png` | A screenshot, issue, document or other resource. |
| `{title: Reconnect journey, url: './docs/score.md#reconnect'}` | A resource with an optional nonblank, single-line title. |
| `{code: '../src/score.rs#L15-L29'}` | The implementation, with an optional line range. |
| `{test: '../tests/score.rs#L42'}` | A test that exercises the behavior. |

Use forward slashes and encode spaces as `%20`. A relative link needs a path. It can include `./`, `../`, a query or a fragment. Absolute filesystem paths, drive letters and network paths such as `//host/file` are invalid.

The compiler checks link syntax offline without opening targets or verifying line numbers. It preserves paths as written when merging modules and exporting products. If you move a declaration, update its relative paths. The package boundary for `file` imports still applies.

The product, feature, flow, structured step or check, action and change all accept `links`. So do CLI programs, groups and commands. On a platform you can link the platform itself, a trace, screen, region, control, inspection or binding.

For reproducible coverage, use a `code` URL pinned to a Git commit and an inclusive line range. The reconciler skips relative links because they carry no revision. A check with `basis: documented` still needs a supporting entry in `model.sources` with an HTTP or HTTPS URL. [Coverage rules](crates/reconciler/README.md#count-product-and-workspace-links)

## Typed calls

In [Matchday’s `open-from-board` flow](tutorial/matchday/main.yaml), the `board` step calls `list-live` and gets a `Match[]`. The next step passes two fields from the first match to `show-score`. The parent flow exports that call’s score with `returns: open`.

```yaml
open:
  use: show-score
  inputs:
    competition: {step: board, path: /0/competition}
    match: {step: board, path: /0/id}
  expect:
    result: {revision: 41, status: live, clock: 67′, home: 1, away: 1, notice: null}
```

### 1. Bind inputs and export a result

An action, flow or action template declares `inputs` as names and types. The declaration determines which callers must supply a value.

| Declaration | `perform` or `use` step | Screen binding | HTTP request or CLI command |
|---|---|---|---|
| `match: MatchId` | May omit in a partial story | Required | Required |
| `match: {type: MatchId, required: true}` | Required | Required | Required |
| `seen: {type: Revision, required: false}` | Optional | Optional | Optional |

Every supplied argument must have a compatible type. To forward an explicitly optional input to a required parameter, give the step a `when` guard describing when the input is present. Choose one form per argument.

| Binding | Value passed to the call |
|---|---|
| `{input: match}` | The current flow’s `match` parameter. |
| `{step: board, path: /0/id}` | The first match’s `id` from the earlier `board` call. |
| `{value: 0}` | A literal checked against the destination schema. Scalars, arrays, objects and null are allowed when the schema accepts them. |

The optional `path` on `input` or `step` is a JSON Pointer. For instance, `/items/0/id` selects the first item’s ID. Escape a slash as `~1` and a tilde as `~0`. Omit the path to pass the whole value. A `value` binding takes no path.

Omitting an argument leaves it unspecified. An explicit `{value: null}` passes null and requires a nullable type. The [runner’s `reuse-workspace` flow](examples/github-actions-runner/main.yaml#L970-L982) uses null to represent a missing cleanup setting. Its [`Clean` type](examples/github-actions-runner/model.yaml#L48-L50) accepts strings and null.

Use `returns: open` for the whole result of one call. Alternatively, `outputs` builds an object from one or more named `step` or `input` selections, each with an optional `path`. In Matchday, a caller selects the score revision from a `sync-match` result with `{step: first, path: /score/revision}`. All named fields are required. Omitting both forms describes a flow with no exported value.

The compiler infers `result` through nested `use` calls, including forward references. The indexed result is a type name or the object schema for named outputs. Exports require unconditional value-producing calls or nonoptional flow inputs. A guarded call can feed a later step with the identical guard. A call expecting an error or `success: false` supplies no result.

Named values match by name. For inline fields, the compiler recognizes equal schemas and simple primitive widening, including integer to number. Prefer a shared `$ref` for constrained types. Paths follow local references, declared properties including `allOf`, and homogeneous arrays. The compiler checks the selected type. Optional field presence, index bounds, union narrowing and arbitrary JSON Schema implication remain outside this check.

### 2. Select an outcome per call

| Form | Meaning |
|---|---|
| `expect: {result: []}` | An exact example result. The compiler validates the literal against the exported type, including objects, arrays and explicit null. |
| `expect: {success: true}` | The invocation succeeds. Use `false` for unspecified failure. A successful query can return the Boolean value `false`. |
| `expect: {error: stale}` | Select an error declared by the called action or flow. |
| `expect: {error: stale, payload: {received: 42, current: 43}}` | Validate a literal error body against its declared payload type. |
| `expect: {check: score-line}` | Select one effective check of this action or flow, including inherited checks. |

Choose at most one outcome. Selecting a check leaves the other rules in force. A caller using `use` can select only checks the child flow declares or inherits.

Declare errors on the action, shared signature or flow. A short entry such as `occupied: conflict` points at an applicable check. Use `{check: late, type: RevisionProblem}` to type the payload. A flow exposes exactly its own `errors` map to callers. Internal steps can handle additional failures.

In Docker Compose’s [`validate-wait-timeout` flow](examples/docker-compose/main.yaml#L592-L604), the same query handles both sides of a boundary.

```yaml
as: operator
story: Find the lower bound for the up command's wait timeout.
when: All other options have their default values.
steps:
  - negative:
      perform: validateUp
      inputs: {wait-timeout: {value: -1}}
      expect: {error: negative_wait_timeout}
  - zero:
      perform: validateUp
      inputs: {wait-timeout: {value: 0}}
      expect: {success: true}
```

The [`upCompatibility` template](examples/docker-compose/model.yaml#L182-L188) gives `wait-timeout` the type `Integer` so both calls are valid. [`validateUp`](examples/docker-compose/main.yaml#L582-L590) maps `negative_wait_timeout` to the `up-timeout` check. The compiler checks the arguments and error name.

The [Compose probe](tools/probes/wait_timeout.go) runs the validator with the default options and again with [conflicting flags](examples/docker-compose/main.yaml#L606-L628). With those flags, zero passes the timeout check and the call fails with `attached_wait`.

### 3. Identify records and describe changes

Declare `changes` on a command. Each change names an `entity` in `model.storage.resources`. For a single key declared in `storage.keys` or the default `storage.key`, use `target: {input: id}`. For a compound key, supply each part exactly once, for example `target: {keys: {shop: {input: store}, sku: {input: item, path: /sku}}}`. Omit the target for an unspecified record.

Retain `from` and `to` for a literal transition. Alternatively name a `field` and one operation. `set` assigns a compatible value, `increment` and `decrement` take a numeric delta, and `add` and `remove` take one compatible array element. Operands and keys reference this command’s inputs and may select a path. For example, `{entity: Item, field: count, increment: {input: order, path: /quantity}}` describes a repeatable rule. Use `when` and checks to qualify the rule. No records, executions, clocks or arithmetic results are stored by the compiler.

## API operations

Put `api` beside the behavior clients can invoke. On an action it exposes the resolved signature, including inherited inputs and errors. On a flow it exposes the flow’s inputs, exported result and declared errors. Steps bind values and select outcomes through `perform` or `use`.

```text
product document
|-- format, version?
|-- model?
|   |-- types?
|   |-- action_templates?
|-- features.<feature>.flows.<flow>
|   |-- inputs?, returns? or outputs?, errors?
|   |-- api?                       inline HTTP or shared reference
|   |-- steps[].<step>             perform an action or use a flow
|   |-- actions.<action>
|       |-- inputs?, result, errors?
|       |-- api?                   inline HTTP or shared reference
|-- apis.<group>?
    |-- title?, version?
    |-- operations.<operation>     HTTP mapping
```

### Inline

[Matchday’s `sync-match` flow](tutorial/matchday/main.yaml) takes two path parameters and an optional query parameter. The phone sends its last seen revision as `after`. A successful response includes the match ID, score and announcement. An unknown match returns a typed error.

```yaml
inputs:
  competition: {type: CompetitionId, required: true}
  match: {type: MatchId, required: true}
  seen: {type: Revision, required: false}
outputs:
  match: {input: match}
  score: {step: current}
  announcement: {step: decide}
errors:
  unknown_match: {check: missing-link, type: MissingMatch}
api:
  group: scores
  id: sync
  http:
    method: GET
    path: /competitions/{competition}/matches/{match}/score
    parameters:
      competition: {in: path}
      match: {in: path}
      seen: {in: query, name: after}
    responses:
      "200": {result: true}
      "404": {error: unknown_match}
```

### Shared

The `publish-score` flow and the `publishScore` command both declare `api: {ref: scores/publish}`. The slash separates the group ID from the operation ID. Both IDs may contain dots. This product-level mapping sends the score as the entire request body.

```yaml
apis:
  scores:
    title: Matchday scores
    version: "1.0.0"
    operations:
      publish:
        http:
          method: PUT
          path: /competitions/{competition}/matches/{match}/score
          parameters:
            competition: {in: path}
            match: {in: path}
          body: score
          responses:
            "200": {result: true}
            "404": {error: unknown_match}
            "409": {error: revision_conflict}
            "422": {error: stale}
```

A shared operation can also name a target directly with `perform: publishScore` or `use: publish-score` alongside `http`. The compiler records the link on the target in its indexed view. Each operation needs an owner. Multiple owners can share a mapping when their input names, types, required flags, result and error payload types agree. Each keeps its own check IDs. Each API group has unique operation IDs and unique method/path pairs.

Map each input once. A `parameters` key names an input. Its `in` selects `path`, `query`, `header`, `cookie` or a JSON `body` field. Use `name` to change the external spelling. Each path placeholder needs a required parameter. For one input that represents the entire JSON body, use `http.body: inputName` and put only non-body inputs in `parameters`.

Quote HTTP status keys and include at least one 2xx response. Use `{result: true}` for a success body and `{result: false}` for an empty response such as `204`. Map every exposed error to a 4xx, 5xx or `default` response. A typed error contributes its schema to the response body.

The Matchday tutorial shares a PUT between `publish-score` and `publishScore`, then adds an inline GET to `sync-match`. The phone passes the first response’s `/score/revision` as the next request’s optional `after` query parameter. [Work through the example](tutorial/README.md#12-give-the-feed-and-the-phone-one-api)

### Generated descriptions

```sh
cargo run --locked -- api tutorial/matchday
cargo run --locked -- openapi tutorial/matchday --api scores -o openapi.json
cargo run --locked -- swagger tutorial/matchday --api scores -o swagger.json
```

The API surface groups operations by name and includes the reachable types in `$defs`. Each operation lists its `targets` with their effective checks. Each entry in `calls` identifies the calling feature, flow, step and its `perform` or `use` target.

OpenAPI 3.1 and Swagger 2.0 use the operation ID, tag the owning features and include `x-idle-targets` and `x-idle-calls`. The group’s `version` supplies `info.version`, falling back to the spec’s `version`, then `unversioned`. An authored spec version also appears as `x-idle-spec-version`.

OpenAPI uses JSON Schema and local `#/components/schemas/` references. Swagger uses `#/definitions/` and inline primitive or array parameters. Swagger export reports unsupported mappings such as cookies, TRACE and schema unions.

In Rust, use `Spec::apis()` for the index, `Spec::api_surface()` for a standalone surface and `Spec::openapi(group)` or `Spec::swagger(group)` for a description. `Spec::state()` preserves the authored placement. `Spec::project()` writes the index to `shared/apis.json` when the product declares APIs.

## Command-line interfaces

Put `cli` on a product or module. Omit it entirely for a library or product with no terminal interface. Each key names one executable. A standalone tool can be as small as `cli: {report: {use: show-report}}` for a flow with no required inputs. You can describe a single path in a larger program and add more later.

An executable or subcommand has exactly one of three fields. Use `commands` for a group of named subcommands, `perform` for an action or `use` for a flow. Groups can nest. Runnable commands keep their target's roles, checks, service, inputs, exported result and declared errors. Both queries and state-changing commands can appear in a CLI. No screen or extra role is required.

In [Matchday's terminal module](tutorial/cli.yaml), `matchday score M17 --output json` calls the same query as the match page. The following entry lives under `cli.matchday.commands`. It inherits `--competition` and `--output` from the executable.

```yaml
score:
  help: Read the latest score for a match.
  perform: readScore
  args: [match]
  stdout: {by: --output, formats: {human: text, json: json}}
  stderr: text
  exits:
    success: 0
    usage: 2
    errors: {unknown_match: 3}
```

### Arguments and options

Bind each required target input exactly once. Optional inputs may be left out. Only `required: false` on a target input makes the binding optional. A default on a bound option can supply a required value when the caller omits the option.

| Field | Meaning |
|---|---|
| `args: [source, destination]` | Positional input IDs, required before optional. |
| `args: [{input: files, mode: variadic}]` | Collect the remaining values in an array. Only the last argument can do this. |
| `args: [task, {input: argv, mode: passthrough}]` | Keep tokens after a literal `--` in a final string array. Otherwise `--` ends option parsing. |
| `options` | Exact spellings such as `--competition` and `-c`. Each option has one `input` or one `type`. |
| `--competition: {input: competition, aliases: [-c]}` | Derive the type from the target. A shared option needs a compatible input of the same type on every descendant. |
| `--output: {type: OutputFormat, default: human}` | A terminal setting uses a named model type and supplies no target argument. Only this form accepts a local `required` flag. |
| `--quiet: {input: quiet, flag: true, default: false}` | A switch supplies true when present. Use a boolean type. |
| `repeat: append` or `repeat: last` | Collect values into an array or keep the last value. |
| `env: {REPORT_NAME: name}` | On a runnable command, map an environment variable directly to an input. |
| `stdin: {input: score, format: json}` | Map standard input to a single target parameter. |

An option can declare an environment fallback such as `env: MATCHDAY_COMPETITION`. An explicit option wins over the environment, which wins over the typed `default`. A missing required value is a usage error. `requires` and `conflicts` list canonical option names and apply to explicitly supplied options after resolving aliases. Defaults do not trigger these rules.

Use `help` and `aliases` on a program, group, command or option. Names and aliases must be distinct among siblings. An inherited option can appear before or after a child name. A descendant cannot shadow its spelling or aliases.

### Streams and outcomes

Input and output formats are `text`, `json`, `jsonl` and `bytes`. For `stdout` or `stderr`, use a format directly, `none` for silence, or a map with `by` and `formats`. The latter must map every value of the named option's string enum exactly once. JSON and JSONL on stdout need an exported result. Use checks for ordering, interruption or partial writes.

The optional `exits` map accepts integer statuses from 0 through 255. Use `success`, `usage`, `failure` and `interrupted` for process outcomes. Under `errors`, name a target error and supply a status, or specify `{code: 4, stdout: payload}` to write its typed payload. Use `stdout: none` for silence on that error. Different outcomes can share a status. Omitting a stream or outcome leaves its behavior unspecified.

### Validation and export

```sh
cargo run --locked -- check tutorial
cargo run --locked -- cli tutorial --product matchday -o cli.json
```

`spec check` validates declarations offline. It never launches the described programs, expands shell expressions or reads the caller's environment or stdin. Use a [separate module](tutorial/workspace.yaml) to select the CLI independently of shared behavior. A module may contain just `format` and `cli`. Each executable has one owner per assembled product.

`spec cli` exports the product name, optional version, command tree and reachable schemas in `$defs`. A runnable command includes its canonical `path`, effective options, resolved `target` and signature. In Rust, `Spec::cli()` returns the index and `Spec::cli_surface()` returns the standalone description. The indexed flow or action lists its command paths under `cli`. `Spec::state()` retains the source mappings without derived fields. With no declarations the export has an empty `cli` map, and `Spec::project()` omits `shared/cli.json`.

## Workspaces and modules

A [workspace](workspaces/kubernetes/workspace.yaml) groups products that live in the same repository. Use it when multiple products share behavior or a model, or when a single product needs to split features across files. Standalone products can continue to use just `main.yaml`.

| Declaration | Meaning |
|---|---|
| `format: idle-spec/0.1.2/workspace` | A manifest, conventionally `workspace.yaml` |
| `modules.<id>.file` | A relative path to a reusable [module](workspaces/kubernetes/modules/labels.yaml) |
| `products.<id>.file` | A relative path to a [product entry](workspaces/kubernetes/kubectl/main.yaml) |
| `products.<id>.modules` | An optional ordered list of distinct module IDs used by this product |
| `format: idle-spec/0.1.2/module` | A file containing one or more of `features`, `apis`, `cli` and inline `model` |

An optional top-level `purpose` in a module file explains what the module contributes. Use nonblank text, which can span several lines. For example, the [labels module](workspaces/kubernetes/modules/labels.yaml) describes why kubectl and the API server share a parser. In Rust, `Workspace::module_purpose(id)` returns this text. Each compiled product keeps its own `product.purpose`.

A module can serve many products. The product supplies its roles, product checks, local features and platforms. Its own model and platform files stay relative to its directory. Workspace references stay inside the manifest directory, including after resolving symbolic links.

The compiler adds the selected declarations to each product before checking references. A flow can call a shared flow with `use` or a shared action with `perform`. Actions can inherit shared [action templates](#action-templates) through `extends` and `with`. Each product sees only its selected modules. Modules form a flat list. There are no implicit imports, nested products or calls across product boundaries.

To show which module declares a flow or action, write `module@id`. For example, [kubectl](workspaces/kubernetes/kubectl/main.yaml) writes `use: labels@parse-label-selector` and `perform: labels@parseLabels`. The [API server](workspaces/kubernetes/apiserver/main.yaml) calls the same declarations with `use: parse-label-selector` and `perform: parseLabels`. The prefix must match a module ID selected by the product, and that module must declare the named flow or action.

Both forms work in steps, feature `uses` lists, API and CLI targets, platform `implements` keys and screen binding `action` fields. Keep declaration IDs and references to product-local flows and actions unqualified. The compiler resolves both spellings to the same ID in indexes and portable exports. Listing both spellings of one flow in a single `uses` or `implements` is a duplicate.

IDs stay local to the resulting product. Two products may each declare a check named `parse-failure`. Two modules selected by the same product must have distinct names within each declaration group, including type names and top-level note keys. Shared storage resources, per-resource keys and relationships are combined. Conflicting global keys or partitions fail validation. Give each declaration one owner and use a dotted ID such as `labels.parse` if needed.

Use `spec check workspaces/kubernetes --product kubectl` to check one member in context. Checking its file directly treats it as a standalone product. In Rust, `Workspace::load` resolves the manifest, `members()` lists the products and `product(id)` compiles one. Each resulting `Spec::state()` is an independent product document. The schema exposes the workspace and module rules at `#/$defs/workspace` and `#/$defs/module`. [JSON Schema](schema/spec.schema.json)

## Package files

For a non-visual product, omit `platforms`. In [pandas](examples/pandas/main.yaml), returning a new table is a query and editing the owning frame is a command. In [Redis](examples/redis/main.yaml), reading a new entry through a consumer group is a command because it changes pending delivery state.

Declare the optional `model` and `platforms` at the top level of `main.yaml`, as in [Daydesk](tests/fixtures/desk-booking/main.yaml). File paths are relative to the package and must stay inside it.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
  ios: {file: ios.yaml, view_format: swiftui}
model: {file: model.yaml}
```

### Shared model

All features and platforms share one model. Put its fields directly under `model` as in the [inline Redis example](tools/reuse/redis/main.yaml), or use `model: {file: model.yaml}` as in [Matchday](tutorial/matchday/main.yaml). The separate file starts with the fields themselves. A file reference cannot be mixed with inline fields. Portable exports always embed the model directly.

Define [types](tutorial/matchday/model.yaml) with JSON Schema. Use `#/$defs/Score` to reference a score inside a schema and `Match[]` for an array of matches in an action. The model also holds [`action_templates`](#action-templates), `storage`, `services`, `context`, `sources` and `notes`.

To migrate from 0.1, update the [format headers](#format-version) on products, workspaces and modules. Move top-level `contracts` to `model.action_templates` in products and modules. If you already have `model.contracts`, rename it to `model.action_templates`. Keep template IDs and all `extends` and `with` references unchanged.

For older packages, move `includes.model.file` to `model.file` or move the contents of `includes.model.document` directly under `model`. Remove the old `includes` key.

### Platform mapping

Each platform accepts a relative `file` or an inline `document`. The supported view formats are `html`, `swiftui` and `json`.

List screen `visits` in order. After the first visit, `via` names a control on the previous screen or records `unresolved-hotspot` or `sequence-only`.

Map steps to visit numbers starting at 1. Visit numbers for one flow must stay in step order. Two steps can share a visit. This is the `follow-match` entry under `flows` in [Matchday’s web.yaml](tutorial/matchday/web.yaml).

```yaml
title: Open the Lisbon match
visits:
  - screen: board
  - screen: detail
    via: {kind: control, control: match-link}
implements:
  open-from-board: {board: 1, open: 2}
```

Use `bindings` to connect a control to an action or run a query on screen load. A screen binding maps every required input to a slot of the same type in `model.context`. It may omit inputs with `required: false`. For example, [Daydesk on iOS](tests/fixtures/desk-booking/ios.yaml) supplies `inputs: {id: bookingId}` to `cancelBooking` when the member uses the cancel control. The three [argument forms](#1-bind-inputs-and-export-a-result) apply to `perform` and `use` steps.
