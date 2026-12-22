# Comparing idle-spec/0.1.1 with API and workflow specifications

A score correction reaches Matchday, but the feed loses its receipt. What should the feed send again? What should the fan see when the phone reconnects? The [Matchday tutorial](tutorial/README.md#13-replay-the-correction-over-http) answers both questions with one sequence of calls.

A product flow describes the sequence and the result a person expects. The HTTP mapping specifies how a client makes each request. An executable test also needs a system to call and a way to reproduce the starting state.

[Comparison table](#what-each-document-describes) · [Worked example](#one-correction-and-two-refreshes) · [Action templates](#action-templates-and-reuse) · [Other standards](#other-standards-and-languages) · [Kubernetes import](#one-http-operation-and-three-product-rules) · [Translation](#what-survives-translation)

## What each document describes

Each row describes semantics a tool can rely on from the published format. A project can add more through extensions, conventions or implementation code.

| Document | Unit of behavior | Input | Output or failure | What the consumer can do |
|---|---|---|---|---|
| [idle-spec/0.1.1 action](FORMAT.md#actions) | Named query or command | Typed parameters, optionally inherited | One result type and errors linked to checks, with optional payload types | Validate roles, arguments, changes and error references |
| [idle-spec/0.1.1 flow](FORMAT.md#flows-and-steps) | A role’s story with steps or checks | Named, typed inputs | Optional step result or named outputs and declared errors | Trace values across calls and connect steps to screen visits |
| [Smithy 2.0][smithy] | Service or resource operation | Input structure | Output structure and modeled error structures | Generate a client or server interface using a protocol model |
| [Swagger 2.0][sw-op] | HTTP method on a path | Parameters, including body or form fields | Status-specific responses, schemas and headers | Describe an HTTP exchange and generate clients |
| [OpenAPI 3.2.1][oa-op] | HTTP operation | Parameters plus a request body with media types | Responses by status, content, headers and links | Describe serialization, response alternatives and related operations |
| [GraphQL September 2026][gql-fields] | Schema field selected by a client | Arguments, literals and variables | Selected fields, execution errors, or a subscription stream | Validate and execute a particular selection against a schema |
| [Arazzo 1.1.0][ar-flow] | Workflow over described operations and other workflows | JSON Schema for inputs, then parameter and payload bindings | Named outputs and success or failure actions | Evaluate criteria on actual responses and route the next step |

**Swagger** here means the 2.0 document format, published in the OpenAPI lineage. Swagger also names a family of tools, including Swagger UI and Swagger Codegen. Those tools can consume descriptions from multiple editions. [Swagger terminology][sw-history] · [OpenAPI publication history][oas-index]

## One correction and two refreshes

In [`retry-correction`](tutorial/matchday/main.yaml#L340-L388), the phone and service start at revision 42. A goal is ruled out and the feed publishes revision 43. Each row is one call in the same flow.

| Step | Request | Expected outcome |
|---|---|---|
| `correct` | PUT revision 43 for match M17 in competition EC | The service replies `applied`. The caller loses the receipt. |
| `retry` | Repeat the same PUT | The service replies `duplicate` and keeps revision 43. |
| `late` | Deliver the previous score at revision 42 | The service replies with HTTP 422 and a `stale` error carrying the received and current revisions. |
| `first` | GET the score with `after=42` | The fan sees 1–1 and hears that the goal was ruled out. |
| `refresh` | GET again with the match ID and revision from `first` | The score stays 1–1 and the announcement is `none`. |

### What the compiler can check

The last call passes `seen: {step: first, path: /score/revision}`. The compiler follows the [named output](FORMAT.md#1-bind-inputs-and-export-a-result) through the score schema and checks the selected value against the input type. A path to the whole score would supply an object where a revision number is required. The [data flow tests](tests/dataflow.rs) exercise incompatible selections.

The `feed` role can invoke `publishScore`. The [command](tutorial/matchday/main.yaml#L135-L154) identifies one match by competition and ID and states when to replace the score. The [web mapping](tutorial/matchday/web.yaml) connects the board and detail screens to queries and gives a reviewer observable checks. The compiler validates the references. To measure announcement timing, the test needs a clock and a running client.

### From a product to an HTTP description

Generate the [scores API](FORMAT.md#api-operations) from the repository root.

```sh
cargo run --locked -- api tutorial/matchday
cargo run --locked -- openapi tutorial/matchday --api scores -o openapi.json
cargo run --locked -- swagger tutorial/matchday --api scores -o swagger.json
```

Both generated descriptions include a PUT and a GET at `/competitions/{competition}/matches/{match}/score`. The GET maps the optional `seen` input to `after`. The PUT accepts a `Score` body. Revision conflicts and stale writes share the `RevisionProblem` schema and use different status codes. The [export tests](tests/api.rs) check the response references, presence flags and named outputs.

The OpenAPI exporter emits **3.1.1** and the Swagger exporter emits **2.0**. The comparison below also covers features of the OpenAPI 3.2 specification. Each generated operation carries `x-idle-targets` and `x-idle-calls` so a reviewer can trace it back to product behavior.

### What other representations add

- A [Smithy operation][smithy] can give the PUT its own input, output and modeled errors. A protocol binding specifies how those shapes travel over the wire. The five-step scenario supplies the delivery order.
- A [GraphQL selection][gql-fields] can request just the fields the phone displays. The client also needs the score revision to make its next request. The reviewer should check the selection as well as the schema.
- An [Arazzo workflow][ar-flow] can pass the first GET response into the next request. A criterion for the third call can check that the stale update failed with the expected status and body. The workflow can then continue to the read steps.

### What changed between Swagger and OpenAPI

| Decision | Swagger 2.0 | OpenAPI 3.x | Consequence for 0.1.1 |
|---|---|---|---|
| Location of inputs | Path, query, header, body or form data. Body and form data are mutually exclusive. | Separate `requestBody` with content by media type. Parameters support cookies. 3.2 also supports an entire `querystring` parameter. | A named input needs a location, encoding and presence rule. |
| Reusable definitions | `definitions`, `parameters`, `responses` and `securityDefinitions` | `components` holds schemas, parameters, request bodies, responses, links and other objects. | Reusing a schema preserves shape. Template checks and their applicability require their own mapping. |
| Type vocabulary | A subset of JSON Schema Draft 4 with Swagger additions | 3.0 uses an extended subset with `nullable`. 3.1 and 3.2 use dialects built on JSON Schema 2020-12. | Modern schemas are closer to `model.types`. Local references, dialect and format behavior still need checking. |
| Response alternatives | Status codes and `default` with operation-level media settings | Exact codes, status ranges and `default`, with per-response media types and headers. 3.2 adds `itemSchema` for sequential media. | One result type can hold a union or a list. Status, representation and stream framing require separate choices. |
| Related interactions | Operations and descriptive documentation | Links can pass values. Callbacks describe related provider requests. Webhooks describe incoming requests independent of a particular call. | A link can carry a value, while a scenario states who acts next and what they expect. |

[Swagger fields][sw-root] · [Swagger schema][sw-schema] · [OpenAPI 3.0][oa30] · [3.1][oa31] · [3.2 parameters][oa-param] · [Media types][oa-media] · [Components][oa-components] · [Callbacks][oa-callback] · [Webhooks][oa-webhook]

OpenAPI security requirements can express alternatives among schemes, conjunctions within a requirement and OAuth or OpenID Connect scopes. For other schemes, 3.2 also permits role names. The product role `feed` may correspond to a claim, a local permission or a human responsibility. Deciding which scheme conveys it affects client behavior. [Security requirements][oa-security]

## Action templates and reuse

An [action template](FORMAT.md#action-templates) can contribute inputs, permissions, a service or shared rules and errors. The compiler resolves one `extends` parent, then the `with` groups, then local fields. Repeated assignments must agree. Each inherited check applies once. The source keeps references and the action index exposes the resolved declaration. [Resolver](src/action_templates.rs) · [Round-trip tests](tests/action_templates.rs)

### How the examples divide the work

| Use | Definitions | Example | What becomes common |
|---|---:|---|---|
| Parent signature | 8 | [Kubernetes `deploymentControl`](examples/kubernetes/model.yaml#L306) | Pause and resume take the same deployment key and operator role, return `Deployment` and declare opposite changes locally. |
| Input group | 3 | [Compose `invocation`, `display` and `container`](examples/docker-compose/model.yaml#L160) | A CLI action selects just the flags it accepts. |
| Checks, optionally with inputs | 2 | [Compose `projectFlags` and `upCompatibility`](examples/docker-compose/model.yaml#L166) | Project flag conflicts and `up` compatibility rules apply to selected consumers. |
| Signature, check and error mapping | 1 | [pandas `nullableLogic`](examples/pandas/model.yaml#L182) | AND, OR and XOR share scalar validation and `TypeError`. Each operation adds its own rule for missing values. [Cases](examples/pandas/main.yaml#L2943) |

Of the 66 actions using action templates, 25 use only `extends`, 40 use both forms and one uses only `with`. All 41 uses of `with` occur in Compose. All 14 templates stand on their own in this collection. The compiler also supports template composition, illustrated by the separate Redis reuse fixture. [Compose actions](examples/docker-compose/main.yaml#L3370) · [Redis fixture](tools/reuse/redis/main.yaml#L36)

The most informative pair is `validateUp` and `cli.up`. One is a query returning `Valid`. The other is a command returning `ExitCode`. Both include `upCompatibility`, which contributes **15 inputs and nine checks**. The query maps `negative_wait_timeout` to the shared `up-timeout` rule. A scenario supplies only `wait-timeout` and contrasts −1 with zero. Both literals are valid integers. The distinction is behavioral. [Template](examples/docker-compose/model.yaml#L182) · [Validation query and cases](examples/docker-compose/main.yaml#L582-L604) · [Command](examples/docker-compose/main.yaml#L3370)

That example explains the restriction on `with`. A group can supply inputs, checks and errors. A shared kind, result, role list or service travels through `extends`. A consumer cannot silently change the shared rule by setting `checks: []`. That setting removes the declaring flow's defaults and retains product, feature and template checks. [Inheritance test](tests/action_templates.rs) · [Conflict tests](tests/action_templates.rs)

### How closely the names match

| Term used elsewhere | Semantics in that language | Fit for the two 0.1.1 mechanisms |
|---|---|---|
| Smithy trait and mixin | A trait annotates a shape. A mixin copies members and traits into another shape of the same kind. Operation mixins can share errors and only `Unit` input/output. | A structure mixin resembles shared inputs. Reusing `deploymentControl` as an operation mixin would lose its typed input and output. [Traits][sm-traits] · [Mixins][sm-mix] · [Operation restriction][sm-opmix] |
| TypeSpec operation `is` and spread | `is` reuses parameters, return type and decorators. `...CommonParams` contributes parameters. Templates can specialize the operation. | The closest syntactic pair to `extends` and `with`. Inherited check IDs and error-to-check mappings are additional 0.1.1 semantics. [Operations][ts-ops] · [Model composition][ts-model] |
| RAML resource type and trait | A resource type supplies resource structure. Parameterized traits supply method properties through `is`. Merge rules give local scalar values precedence. | Resembles reusable groups of options or responses. Conflicting values in 0.1.1 fail compilation. [Resource types and traits][raml] · [Merge algorithm][raml-merge] |
| AsyncAPI operation and message traits | Operation traits exclude action, channel, messages and traits. Message traits exclude payload and traits. The target retains its own properties during merge. | A precedent for restricting which fields a reusable group may supply. The permitted fields differ. [Operation traits][aa-ot] · [Message traits][aa-mt] · [Merge][aa-merge] |
| OpenAPI components and JSON Schema `allOf` | Components provide reusable definitions. `allOf` requires an instance to satisfy every subschema. | A schema intersection constrains values. Resolving action fields and propagating named checks is a separate operation. [Components][oa-components] · [Intersection][js-allof] |
| GraphQL fragment and interface | A fragment shares a selection of fields. An interface specifies fields implementing types must provide. | A fragment reuses a client's requested shape. An interface establishes conformance. Neither term by itself communicates the propagation of action rules. [Fragments][gql-fragments] · [Interfaces][gql-interfaces] |
| Arazzo component and reusable object | Components hold input schemas, parameters and success or failure actions. A reusable object references one of these declarations. | Good correspondence for a common parameter or response-handling policy. Arazzo actions govern workflow control. [Components][ar-components] · [Reusable objects][ar-reuse] |

Reuse also happens at a larger scale. A workspace module can supply features, APIs and an inline model. In the Kubernetes workspace both products share `parseLabels` and its `invalid` error. One product stops before fetching metrics. The other passes the parse error to the authorizer. Each product supplies its own role and consequence. A shared interface alone would describe only the common parser. [Module](workspaces/kubernetes/modules/labels.yaml) · [kubectl](workspaces/kubernetes/kubectl/main.yaml) · [API server](workspaces/kubernetes/apiserver/main.yaml)

## Other standards and languages

### Values, presence and errors

| Reference | What it can express | Consequence for a 0.1.1 model |
|---|---|---|
| [JSON Schema 2020-12][js-core] | Reusable schemas, value constraints, composition and object member presence. `required` controls presence. The property's type controls whether `null` is a value. | `model.types` supplies local definitions. A required field inside a supplied object is checked even when the calling step leaves other top-level parameters unspecified. [Presence][js-required] · [Types][js-type] |
| [JSON Pointer, RFC 6901][pointer] | A path selects one location in a JSON value, with escapes for `/` and `~`. | A 0.1.1 `path` traverses a **schema** during checking. `/items/0/id` can be well typed even when a particular response contains an empty array. [Path selection](src/domain/links.rs) |
| [HTTP Problem Details, RFC 9457][problem] | A problem type URI identifies a class of failure. The body can carry detail, an occurrence identifier and problem-specific fields. | `stale` carries the received and current revisions. An HTTP adapter could place them in extension fields and assign a problem type URI. [Type][problem-type] · [Extensions][problem-ext] |
| [WSDL 2.0][wsdl-op] | An interface operation references ordinary and fault messages within an exchange pattern. Bindings supply message formats and protocols. Endpoints locate services. | A 0.1.1 service names a responsibility. A WSDL translation also needs a message exchange pattern, typed faults and a binding to describe an endpoint. [Bindings][wsdl-binding] · [Endpoints][wsdl-endpoint] |

Two layers use schemas inside this repository. CDDL defines the syntax of the specification document. Build-time generation produces the editor grammar and the JSON Schema that checks the document. The product author separately supplies JSON Schemas for domain values. The Rust compiler validates those schemas, checks local references, enables format validation and checks literal arguments and expected results. [Source grammar](schema/spec.cddl#L1) · [Generation](README.md#change-the-grammar) · [Domain validation](src/domain.rs) · [Validator options](src/lib.rs)

Reference compatibility is deliberately narrower than proving that every possible value of one schema satisfies another. Named endpoints preserve type identity. Inline fields support equal schemas and limited primitive widening, such as integer to number. Static navigation supports declared properties, local references, `allOf` and homogeneous arrays. Optional-field presence, array bounds and general union narrowing remain runtime or author questions. [Compatibility implementation](src/domain/links.rs) · [Schema references][js-ref] · [Format vocabularies][js-format]

The runner's `reuse-workspace` example calls its first step `omitted`. Its actual binding is `clean: {value: null}`. The model deliberately includes null in `Clean`. Dropping that binding would make the scenario less specific. For a wire format, omission, a present null, a defaulted value and an unknown string can each have different semantics. [Runner case](examples/github-actions-runner/main.yaml#L978) · [Clean schema](examples/github-actions-runner/model.yaml#L48)

### Remote calls, streams and events

| Reference | Native behavior | How it changes the example |
|---|---|---|
| [gRPC][grpc] and [Protocol Buffers, proto3][proto] | Unary, client-streaming, server-streaming and bidirectional methods. A call has a final status and can have a deadline. Protobuf tracks field numbers and presence. | A unary `publishScore` needs request and reply messages and an error mapping. An array of scores is one finite value. A score stream also needs ordering, termination and cancellation behavior. [RPC lifecycle][grpc-life] · [Errors][grpc-errors] · [Field presence][proto-presence] |
| [AsyncAPI 3.1.0][aa-op] | Application-relative `send` and `receive` operations on channels, payloads, headers, protocol bindings, correlation and optional replies. | A consumer receiving a Redis stream entry may change pending state. Message direction and state mutation are independent. The 0.1.1 command captures the effect. AsyncAPI can describe the channel, message and reply. [Messages][aa-message] · [Replies][aa-reply] · [Correlation][aa-correlation] |
| [CloudEvents 1.0.2][ce] | The event envelope has `source`, `id`, `specversion` and `type`. The pair `source` and `id` identifies a distinct event. | Two deliveries can carry the same identity. The product still defines the consequence of a duplicate, a stale revision or a conflicting payload. [Event identity][ce-id] |

In Redis, two groups acknowledge one pending entry. The first `ackAndDelete` expects `[2]`. The second expects `[1]`. A final history read expects `[]`. An event envelope can identify the delivered message, and AsyncAPI can describe where it travels. The product check explains why the entry stays readable after the first acknowledgment and disappears after the second. [Redis case](examples/redis/main.yaml)

The Matchday tutorial models a different duplicate rule. Two deliveries of revision 42 yield `applied` and `duplicate`. The fan should see 2–1 within five seconds and receive one announcement. A monitoring system needs timestamps for acceptance and visibility to evaluate that metric. A workflow step timeout measures the interval a runner waits for a step. [Score update](tutorial/matchday/main.yaml#L156) · [Fan-visible metric](tutorial/matchday/main.yaml#L187) · [Arazzo timeout][ar-timeout]

### Workflow execution, state and tests

| Reference | What drives behavior | Where 0.1.1 gives different information |
|---|---|---|
| [Open Workflow DSL 1.1.0][ow-task] | Tasks transform input and output, export context, branch, fork, listen and retry. A call can target an OpenAPI operation. | A 0.1.1 step may be a sentence or a partial call. Execution requires an implementation, complete arguments, evaluated conditions and a termination policy. [Call][ow-oa] · [Export][ow-export] · [Fork][ow-fork] · [Retry][ow-retry] |
| [W3C SCXML 1.0][scxml] | Events and guards enable transitions. A state chart can specify nested or parallel states and executable transition content. | `Match.score` records a field change for one keyed record. Turning it into a state machine requires initial states, event selection and behavior for other transitions. [Parallel states][sc-parallel] · [Interpreter][sc-engine] |
| [Gherkin with Cucumber][gherkin] | A scenario gives context, stimulus and observable outcomes. Step definitions execute the steps. Scenario Outlines repeat them over examples. | A scenario can send a correction twice and assert that the second receipt is `duplicate`. Its step definitions must establish the starting revision and observe the response. [Steps][gh-steps] · [Assertions][gh-then] · [Outlines][gh-outline] |

The pandas `reject-duplicate-account` scenario illustrates a retry that changes its input. The first join expects `MergeError`. An engineer investigates, a later call receives the corrected table and the flow returns an audit. A blind retry of the first request would repeat the defective join. A runnable translation needs the correction event and the source of the corrected table. [pandas scenario](examples/pandas/main.yaml#L1017)

### Versioning and change review

The `format` field selects the 0.1.1 grammar and document kind. The optional top-level `version` labels the authored spec. Each API group can declare a separate version. The integer `product.revision` remains independent. A workspace resolves selected modules in each product's scope. The Rust API exposes a portable source, an indexed view, reachable actions and reverse impact for a flow. `note` and `lock` govern source reconciliation. These facilities help reviewers locate consumers and preserve authored decisions. [Format](FORMAT.md#format-version) · [Workspace](FORMAT.md#workspaces-and-modules) · [Impact](src/graph.rs) · [Locks](FORMAT.md#human-notes-and-locks)

Compatibility across releases needs its own test. Smithy documents compatibility rules for changing operation shapes. Protobuf ties binary compatibility to field numbers and wire types. GraphQL exposes deprecation information through introspection. An OpenAPI Overlay can target document nodes with JSONPath and change, copy or remove content. A successfully compiled 0.1.1 snapshot tells a reviewer that its own references resolve. Comparing two snapshots requires a decision about which published consumers and behaviors count as compatible. [Smithy evolution][sm-evolution] · [Protobuf changes][proto-wire] · [GraphQL deprecation][gql-deprecate] · [Overlay 1.2.0][overlay]

## One HTTP operation and three product rules

The repository includes a real Swagger 2.0 import. The pinned Kubernetes description has **588 paths, 838 definitions and 1,175 operation IDs**. Comparing IDs with `examples/kubernetes/coverage.tsv` gives an exact match. Of those rows, 23 explicitly link to reviewed product checks. That count measures links recorded by the study. It gives no estimate of how much behavior the tests exercise. [Pinned Swagger document][kube-api] · [Inventory](examples/kubernetes/coverage.tsv) · [Study](examples/PHASES.md#kubernetes)

Consider `patchAppsV1NamespacedDeployment`. It accepts `PATCH /apis/apps/v1/namespaces/{namespace}/deployments/{name}`. The path parameters and patch body are required. Five query parameters are optional. The operation lists five request media types. Both `200` and `201` return a Deployment, and `401` describes an unauthorized request. A single inventory row links this operation to three distinct checks. [Inventory row](examples/kubernetes/coverage.tsv#L545)

| Product action | What the operator means | What the product checks |
|---|---|---|
| `patchTemplate` | Change the selected container's image | A matching ReplicaSet may be reused even if its generated hash differs. [Update template](examples/kubernetes/main.yaml#L675) |
| `pauseDeployment` | Hold rollout while editing | The controller suspends progress estimates during the pause. [Pause](examples/kubernetes/main.yaml#L905) |
| `resumeDeployment` | Continue a paused rollout | With a progress deadline, the progression condition is updated before rollout continues. [Resume](examples/kubernetes/main.yaml#L939) |

The importer copies definitions, rewrites local references into `$defs`, combines path and operation parameters, derives a result from successful response schemas and preserves HTTP metadata under `model.notes.interfaces`. It maps a declared `401` to an unauthorized case. For the PATCH above, `200` and `201` yield the same result type. Recovering the status distinction requires the retained response metadata. [Import logic](tools/expand.py) · [Metadata and negative cases](tools/expand.py)

The import also exposes a naming trap. The script classifies GET as a query except when Kubernetes labels the operation `connect`. Nine GET operations in this document carry that label. OpenAPI 3.2 additionally uses the field `query` for the HTTP method `QUERY`. In 0.1.1 the distinction between query and command concerns state effects. A converter needs a policy for mapping method and product semantics. [Classification](tools/expand.py) · [OpenAPI method field][oa-query]

## What survives translation

| Direction | Directly available | Additional decisions |
|---|---|---|
| 0.1.1 → Smithy or TypeSpec | Resolved names, named arguments, result shape, error codes and any payload types | Operation-specific structures, service boundaries, identifiers and protocol bindings |
| 0.1.1 → Swagger or OpenAPI | Mapped HTTP operations, parameters, typed responses, call sites and owning declarations | Authentication, server configuration, unsupported schema features and policies for pagination and streaming |
| Swagger or OpenAPI → 0.1.1 | Operation descriptions, parameter and response schemas, examples, security declarations and available links | Product roles and goals, a domain result across variants, whether the action mutates state, record identity, which failure rule applies and which sequence users actually follow |
| 0.1.1 ↔ GraphQL | Candidate fields, arguments, value types and selected data paths | Input versus output types, nullability, selected fields per request, connection shapes, subscription streams and domain errors versus execution errors |
| 0.1.1 → Arazzo | Ordered `perform` and `use` steps, literal bindings, value paths, expected examples and the selected export | Source operation references, complete requests, evaluation of prose guards and checks, response selectors, credentials and recovery behavior |
| Arazzo → 0.1.1 | Ordered paths through the workflow, operation references, inputs, criteria and output dependencies | Which path represents the story, how to express retries or branches, which outputs to expose together and what happens to asynchronous dependencies |
| 0.1.1 → executable acceptance tests | Actor, story, initial context, step IDs, checks, expected values and error codes | Fixtures, control or API adapters, observation points, clocks and repeatable setup and cleanup |

## Method and verification

The [five source-backed products](examples/README.md) declare 67 features, 544 flows, 459 actions and 652 distinct checks. The template counts above use direct references in the product YAML. The Matchday tutorial, the Redis reuse fixture and the Kubernetes workspace are separate examples.

Run from the repository root to check the products and exercise template resolution, data flow and HTTP exports.

```sh
cargo run --locked -- check examples
cargo run --locked -- check tutorial/matchday
cargo run --locked -- check workspaces/kubernetes
cargo test --locked --test action_templates --test dataflow --test api
```

[smithy]: https://smithy.io/2.0/spec/service-types.html#operation
[sm-traits]: https://smithy.io/2.0/spec/model.html#traits
[sm-mix]: https://smithy.io/2.0/spec/mixins.html#mixins
[sm-opmix]: https://smithy.io/2.0/spec/mixins.html#operation-mixins
[sm-evolution]: https://smithy.io/2.0/guides/evolving-models.html#updating-operations
[sw-op]: https://spec.openapis.org/oas/v2.0.html#operation-object
[sw-root]: https://spec.openapis.org/oas/v2.0.html#swagger-object
[sw-schema]: https://spec.openapis.org/oas/v2.0.html#schema-object
[sw-history]: https://swagger.io/docs/specification/v3_0/about/#what-is-swagger
[oas-index]: https://spec.openapis.org/oas/
[oa30]: https://spec.openapis.org/oas/v3.0.4.html#schema-nullable
[oa31]: https://spec.openapis.org/oas/v3.1.2.html#schema-object
[oa-op]: https://spec.openapis.org/oas/v3.2.1.html#operation-object
[oa-param]: https://spec.openapis.org/oas/v3.2.1.html#parameter-object
[oa-components]: https://spec.openapis.org/oas/v3.2.1.html#components-object
[oa-media]: https://spec.openapis.org/oas/v3.2.1.html#media-type-object
[oa-callback]: https://spec.openapis.org/oas/v3.2.1.html#callback-object
[oa-webhook]: https://spec.openapis.org/oas/v3.2.1.html#oas-webhooks
[oa-security]: https://spec.openapis.org/oas/v3.2.1.html#security-requirement-object
[gql-fields]: https://spec.graphql.org/September2026/#sec-Field-Arguments
[gql-fragments]: https://spec.graphql.org/September2026/#sec-Language.Fragments
[gql-interfaces]: https://spec.graphql.org/September2026/#sec-Interfaces
[gql-deprecate]: https://spec.graphql.org/September2026/#sec-Schema-Introspection.Deprecation
[ar-flow]: https://spec.openapis.org/arazzo/v1.1.0.html#workflow-object
[ar-components]: https://spec.openapis.org/arazzo/v1.1.0.html#components-object
[ar-reuse]: https://spec.openapis.org/arazzo/v1.1.0.html#reusable-object
[ar-timeout]: https://spec.openapis.org/arazzo/v1.1.0.html#stepTimeout
[aa-op]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#operation-object
[aa-ot]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#operation-trait-object
[aa-mt]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#message-trait-object
[aa-merge]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#traits-merge-mechanism
[aa-message]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#message-object
[aa-reply]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#operation-reply-object
[aa-correlation]: https://www.asyncapi.com/docs/reference/specification/v3.1.0#correlation-id-object
[raml]: https://github.com/raml-org/raml-spec/blob/3ba244ade44c2757f2038767d88e3647543d535a/versions/raml-10/raml-10.md#resource-types-and-traits
[raml-merge]: https://github.com/raml-org/raml-spec/blob/3ba244ade44c2757f2038767d88e3647543d535a/versions/raml-10/raml-10.md#algorithm-of-merging-traits-and-methods
[ts-ops]: https://typespec.io/docs/language-basics/operations/#reusing-operations
[ts-model]: https://typespec.io/docs/language-basics/models/#model-composition
[js-core]: https://json-schema.org/draft/2020-12/json-schema-core#name-schema-re-use-with-defs
[js-allof]: https://json-schema.org/draft/2020-12/json-schema-core#name-allof
[js-ref]: https://json-schema.org/draft/2020-12/json-schema-core#name-schema-references
[js-type]: https://json-schema.org/draft/2020-12/json-schema-validation#name-type
[js-required]: https://json-schema.org/draft/2020-12/json-schema-validation#name-required
[js-format]: https://json-schema.org/draft/2020-12/json-schema-validation#format
[pointer]: https://www.rfc-editor.org/rfc/rfc6901.html#section-4
[problem]: https://www.rfc-editor.org/rfc/rfc9457.html#section-3
[problem-type]: https://www.rfc-editor.org/rfc/rfc9457.html#name-type
[problem-ext]: https://www.rfc-editor.org/rfc/rfc9457.html#name-extension-members
[wsdl-op]: https://www.w3.org/TR/wsdl20/#InterfaceOperation
[wsdl-binding]: https://www.w3.org/TR/wsdl20/#Binding
[wsdl-endpoint]: https://www.w3.org/TR/wsdl20/#Endpoint
[grpc]: https://grpc.io/docs/what-is-grpc/core-concepts/#service-definition
[grpc-life]: https://grpc.io/docs/what-is-grpc/core-concepts/#rpc-life-cycle
[grpc-errors]: https://grpc.io/docs/guides/error/#standard-error-model
[proto]: https://protobuf.dev/programming-guides/proto3/#services
[proto-presence]: https://protobuf.dev/programming-guides/proto3/#field-presence
[proto-wire]: https://protobuf.dev/programming-guides/proto3/#updating
[ce]: https://github.com/cloudevents/spec/blob/v1.0.2/cloudevents/spec.md#required-attributes
[ce-id]: https://github.com/cloudevents/spec/blob/v1.0.2/cloudevents/spec.md#id
[ow-task]: https://github.com/open-workflow-specification/specification/blob/v1.1.0/dsl-reference.md#task
[ow-oa]: https://github.com/open-workflow-specification/specification/blob/v1.1.0/dsl-reference.md#openapi-call
[ow-fork]: https://github.com/open-workflow-specification/specification/blob/v1.1.0/dsl-reference.md#fork
[ow-export]: https://github.com/open-workflow-specification/specification/blob/v1.1.0/dsl-reference.md#export
[ow-retry]: https://github.com/open-workflow-specification/specification/blob/v1.1.0/dsl-reference.md#retry
[scxml]: https://www.w3.org/TR/scxml/#transition
[sc-parallel]: https://www.w3.org/TR/scxml/#parallel
[sc-engine]: https://www.w3.org/TR/scxml/#AlgorithmforSCXMLInterpretation
[gherkin]: https://cucumber.io/docs/gherkin/reference/#example
[gh-steps]: https://cucumber.io/docs/gherkin/reference/#steps
[gh-then]: https://cucumber.io/docs/gherkin/reference/#then
[gh-outline]: https://cucumber.io/docs/gherkin/reference/#scenario-outline
[overlay]: https://spec.openapis.org/overlay/v1.2.0.html#action-object
[kube-api]: https://raw.githubusercontent.com/kubernetes/kubernetes/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/api/openapi-spec/swagger.json
[oa-query]: https://spec.openapis.org/oas/v3.2.1.html#path-item-query
