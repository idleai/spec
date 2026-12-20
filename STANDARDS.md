# Comparing idle-spec/0.1 with API and workflow specifications

This study uses the 0.1 grammar and examples at commit `6c01eed`. In 0.1.1 the `contracts` in this study are [action templates](FORMAT.md#action-templates) declared under `model.action_templates`. Version 0.1.1 also adds explicit input requirements, named flow outputs, typed errors and HTTP mappings. The current compiler exports OpenAPI 3.1 and Swagger 2.0. [Current format](FORMAT.md) · [Worked API example](tutorial/README.md#12-give-the-feed-and-the-phone-one-api)

A staff member scans a ticket twice. The first scan admits the holder. The second must fail for the **same ticket**. A reviewer needs to know who can scan it, how the second call identifies it, which record changes, what failure to expect and where the rule came from. A client developer also needs a callable interface. A test runner needs a way to recognize the expected failure in a real response. [Eventbrite case](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/main.yaml#L274)

**Smithy is the closest match for a 0.1 action. Arazzo is the closest match for a sequence of typed calls.** In 0.1 a feature describes a goal, a flow tells a role's story, and actions connect that story to checks, stored records and optional screen controls. The same HTTP operation can serve several of those goals. In the repository's Kubernetes example, one PATCH operation maps to separate rules for editing a deployment, pausing it and resuming it.

[Comparison table](#what-each-document-describes) · [Repository measurements](#what-the-examples-use) · [Ticket example](#two-scans-of-one-ticket) · [Contracts and reuse](#contracts-and-reuse) · [Other standards](#other-standards-and-languages) · [Kubernetes import](#one-http-operation-and-three-product-rules) · [Translation limits](#what-survives-translation) · [Method](#method-and-verification)

## What each document describes

Each row describes semantics a tool can rely on from the published format. A project can add more through extensions, conventions or implementation code.

| Document | Unit of behavior | Input | Output or failure | What the consumer can do |
|---|---|---|---|---|
| [idle-spec/0.1 action](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#actions) | Named query or command | Named, typed parameters | One result type and error codes linked to checks | Validate roles, types, references to rules and declared changes |
| [idle-spec/0.1 flow](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#flows-and-steps) | Story with steps or checks | Named, typed parameters | Optional result of one selected call | Trace values across calls and map steps to screen visits |
| [Smithy 2.0][smithy] | Service or resource operation | Input structure | Output structure and modeled error structures | Generate a client or server interface using a protocol model |
| [Swagger 2.0][sw-op] | HTTP method on a path | Parameters, including body or form fields | Status-specific responses, schemas and headers | Describe an HTTP exchange and generate clients |
| [OpenAPI 3.2.1][oa-op] | HTTP operation | Parameters plus a request body with media types | Responses by status, content, headers and links | Describe serialization, response alternatives and related operations |
| [GraphQL September 2026][gql-fields] | Schema field selected by a client | Arguments, literals and variables | Selected fields, execution errors, or a subscription stream | Validate and execute a particular selection against a schema |
| [Arazzo 1.1.0][ar-flow] | Workflow over described operations and other workflows | JSON Schema for inputs, then parameter and payload bindings | Named outputs and success or failure actions | Evaluate criteria on actual responses and route the next step |

**Swagger** here means the 2.0 document format, published in the OpenAPI lineage. Swagger also names a family of tools, including Swagger UI and Swagger Codegen. Those tools can consume descriptions from multiple editions. [Swagger terminology][sw-history] · [OpenAPI publication history][oas-index]

### How to read a 0.1 package

- A feature can declare flows or include them through `uses`. A step can express intent, call an action with `perform` or call another flow with `use`. The compiler checks the resulting flow graph for cycles. Actions retain the rules of their declaring feature and flow across calls. [Flows](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#flows-and-steps) · [Graph construction](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/graph.rs#L256)
- An action declares what it accepts, its result type, allowed roles and possible errors. A command can also describe ordered changes to stored records. The compiler resolves contracts before checking calls. A flow can export a result through `returns`, which names a local step. [Actions](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#actions) · [Call typing](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/domain/links.rs#L85)
- A check states an expected behavior. A call can select one `expect` form, using a literal result, a success flag, an error code or an applicable check ID. A documented check needs a supporting source URL. Code and test links identify implementation evidence. [Checks](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#checks) · [Outcomes](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#2-select-an-outcome-per-call)
- A platform can connect a step to a numbered screen visit and a control to an action. For example, Eventbrite's iOS admission-code screen calls `retrieveTicket` on load using the `retrieveTicketOrder` context slot. [Platform mapping](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#platform-mapping) · [iOS binding](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/ios.yaml#L61)

## What the examples use

The 15 checked-in products contain **98 features, 686 flows, 574 actions and 790 distinct check declarations**. These counts describe this collection at commit `6c01eed`. The visual products and the five source-backed studies have different levels of detail. [Product catalog](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/README.md)

| Products | Flows exporting a value | Actions using a contract | Calls leaving inputs unspecified¹ | Flows passing a prior result to a later call |
|---|---:|---:|---:|---:|
| 10 visual | 7 / 142 | 0 / 115 | 114 / 126 | 5 |
| 5 non-visual | 449 / 544 | 66 / 459 | 129 / 967 | 76 |
| **All 15** | **456 / 686** | **66 / 574** | **243 / 1,093** | **81** |

¹ The denominator includes only calls whose target declares at least one input. Of the 243 incomplete bindings, 168 supply none and 75 supply a subset. An author can leave details open in a story. Turning each story into a runnable request requires a source for each required value. The 63 screen bindings follow a stricter rule and cover every action input with a matching context type. [Call rules](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#1-bind-inputs-and-export-a-result) · [Screen validator](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/surface.rs#L98)

- **The exported value can come from earlier in the story.** Of the 456 flows with `returns`, 117 contain another call after the selected step. In 60 flows the exported value comes from a child flow. A translation that always takes the last response loses information.
- **A result can be a collection or a scalar.** Ninety actions use the `T[]` shorthand. A unary RPC translation needs an enclosing Protobuf message or Smithy output structure for such a result. Adding that wrapper changes where a later step finds its value.
- **A successful call can return null.** Three calls explicitly expect `{result: null}`. This describes a value that must satisfy the result schema. A call expecting `{success: false}` describes a failure and cannot supply a value to a later step. [Redis example](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/redis/main.yaml#L441) · [Call result logic](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/graph.rs#L322)
- **A command may describe only part of a state change.** Of 321 commands, 133 declare changes. Of 160 changes, 81 identify a target record. Inferring a complete state machine from these declarations would require additional decisions about identity and transition conditions. [Changes](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#3-identify-records-and-describe-changes)

### One purchase across web and iOS

The visual examples contain 99 traces and 240 screen declarations. In Eventbrite, the attendee's `buy-ticket` flow passes the issued order's `/id` to `retrieve-ticket`. Its `order` step maps to the confirmation screen on both platforms. The web trace reaches confirmation on visit 3 after checkout. The iOS trace records confirmation on visit 2. Both preserve the same logical step and result. [Purchase flow](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/main.yaml#L69) · [Web trace](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/web.yaml#L24) · [iOS trace](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/ios.yaml#L43)

The web checkout separately binds its `place-order` control to `issueOrder` with three typed context slots. The trigger is on checkout even though the flow step points to confirmation. An API client needs the call arguments. A UI test also needs to know **where to act and where to observe the result**. The compiler checks control references and the order of the step-to-visit mappings. [Checkout binding](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/web.yaml#L96) · [Trace checks](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/surface.rs#L54)

## Two scans of one ticket

The six representations below follow the same case. The repository supplies the ticket type, staff role, two calls and admission rule. For the HTTP examples, assume `POST /tickets/{ticket}/scans` with a nonempty string ID, JSON, `200` for admission and `409` with `{"code":"already_used"}` for a duplicate. These are illustrative transport decisions. The examples assume a staff session. A real service would also need a mapping from that role to its authorization policy. [Source flow](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/main.yaml#L274) · [Ticket schema](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/model.yaml#L65)

### idle-spec/0.1

The following excerpt keeps the data dependencies of `check-in-ticket`. The step named `admit` also supplies the public result of the flow.

```yaml
inputs: {ticket: Id}
returns: admit
steps:
  - admit:
      perform: scanTicket
      inputs: {ticket: {input: ticket}}
      expect: {success: true}
  - scan:
      perform: scanTicket
      inputs: {ticket: {step: admit, path: /id}}
      expect: {error: already_used}
      when: Someone presents the same ticket a second time.
```

The `scanTicket` command allows `staff`, returns `Ticket` and targets the record identified by its `ticket` input. It declares `used` changing from `false` to `true`. Its `already_used` code selects the proposed check `scanTicket-already-used`. A separate documented check called `admit` describes the organizer app's error display. The flow's `returns: admit` resolves to the **step** even though a check has the same spelling. [Declaration](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/main.yaml#L291) · [Documented source](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/model.yaml#L169)

The parent flow `run-admission` can consume the returned ticket. It sees the child's effective flow checks. The action's error codes stay scoped to calls of that action. This allows a flow to describe recovery internally while exposing the earlier successful result. [Caller](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/eventbrite/main.yaml#L255) · [Result inference](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/graph.rs#L298)

#### What the compiler catches

The original product passed `spec check`. Each experiment below starts from a fresh copy of its complete portable document.

| Change to the example | Outcome | What the result establishes |
|---|---|---|
| Perform the first call as `attendee` | Rejected | The declared role must satisfy `allow` at the call site. |
| Bind the second ticket to `/used` | Rejected | The path yields `Flag`, while the parameter expects `Id`. |
| Bind it to `/order` | Accepted | Both `Ticket.id` and `Ticket.order` use `Id`. A valid type can still describe the wrong relationship. |
| Omit the second call's entire `inputs` map | Accepted | A scenario may specify only part of a call. |
| Supply `{value: null}` for the same input | Rejected | The supplied value must satisfy the nonempty string schema. |
| Replace `already_used` with an unknown code | Rejected | The selected code must exist on the action. |
| Replace the duplicate's expectation with `{success: true}` | Accepted | The compiler checks the form. A behavioral test must determine which outcome actually occurs. |
| Point `returns` at `scan` | Rejected | A conditional call cannot supply a guaranteed result. Removing its guard still leaves an expected failure with no value. |
| Have the parent expect `already_used` on `use: check-in-ticket`, removing the parent's export | Rejected | A child flow exposes its own result and checks. |
| Change `scanTicket` to a query while keeping its change | Rejected | Only commands can declare writes. |
| Remove the source supporting the documented `admit` check | Rejected | Documented rules require an explicit evidence link. |

The `/order` case is sensitive to the model. Kubernetes uses distinct `Name` and `Namespace` types with identical string constraints. Its regression test exchanges the two key bindings and the compiler rejects the swap. Type identity distinguishes the two concepts. Verifying that two values of a single type denote the same record still requires the correct binding or an equality assertion. [Kubernetes types](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/model.yaml#L2) · [Regression test](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tests/dataflow.rs#L435) · [Compatibility rules](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/domain/links.rs#L68)

### Smithy 2.0

Smithy models an operation's input, output and errors as structures. An omitted input or output defaults to `Unit`. Dedicated structures leave room to add fields later. The inline `:=` syntax creates named input and output structures automatically. [Operation][smithy] · [Inline structures][sm-inline]

```smithy
$version: "2"
namespace example.admission

@length(min: 1)
string Id

structure Ticket {
    @required
    id: Id
    @required
    order: Id
    @required
    used: Boolean
}

operation ScanTicket {
    input := { @required ticket: Id }
    output := { @required ticket: Ticket }
    errors: [AlreadyUsed]
}

@error("client")
structure AlreadyUsed {}
```

The result now sits under `ticket`. A consumer would navigate `/ticket/id` in this modeled output. The business error has its own structure and a client classification. The 0.1 check ID and evidence still need a separate association. The inverse mapping of a Smithy error with fields such as `firstScannedAt` would lose those typed fields if it kept only a code-to-check mapping. [Error trait][sm-error]

Smithy can associate operations with resource identifiers, properties and lifecycle roles. `@readonly` describes an effectively read-only operation. `@idempotent` concerns the intended effect of repeating a request. Reaching the same final `used` value can coexist with different responses to the two scans. Neither the word `command` nor a duplicate error determines a safe retry policy after a lost response. [Resources][sm-resource] · [Read-only][sm-read] · [Idempotence][sm-idempotent]

The protocol layer can add HTTP labels, status codes, authentication schemes and serialization. In 0.1, `service` identifies a responsibility and `allow` identifies eligible product roles. A service owner supplies the correspondence. [HTTP bindings][sm-http] · [Authentication][sm-auth] · [Service grammar](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/schema/spec.cddl#L289)

### Swagger 2.0

A Swagger document fixes the path, method, parameter location, response status and payload schema. In this binding the ID travels in the path and the response body carries either a ticket or an object with a single allowed code. [Operation][sw-op] · [Parameters][sw-param] · [Responses][sw-response]

```yaml
swagger: "2.0"
info: {title: Ticket scans, version: "1"}
produces: [application/json]
paths:
  /tickets/{ticket}/scans:
    post:
      operationId: scanTicket
      parameters:
        - {name: ticket, in: path, required: true, type: string, minLength: 1}
      responses:
        "200":
          description: Admitted
          schema: {$ref: "#/definitions/Ticket"}
        "409":
          description: Already used
          schema:
            type: object
            required: [code]
            properties:
              code: {type: string, enum: [already_used]}
definitions:
  Ticket:
    type: object
    additionalProperties: false
    required: [id, order, used]
    properties:
      id: {type: string, minLength: 1}
      order: {type: string, minLength: 1}
      used: {type: boolean}
```

The two responses are alternatives for one operation. A reader can learn what a duplicate looks like. The ordered test still needs the first ticket's identity, a second presentation and a way to check the response. In 0.1 those relationships live on the calling steps.

### OpenAPI 3.2.1

The modern description adds a link named `scanAgain`. It binds the next path parameter to the previous response's `id`. This captures the same data dependency as `{step: admit, path: /id}`. A Link Object describes a possible traversal. The decision to follow it and the expected outcome of that traversal belong to the scenario. [Links][oa-link] · [Runtime expressions][oa-expression]

```yaml
openapi: 3.2.1
info: {title: Ticket scans, version: "1"}
paths:
  /tickets/{ticket}/scans:
    post:
      operationId: scanTicket
      parameters:
        - name: ticket
          in: path
          required: true
          schema: {$ref: "#/components/schemas/Id"}
      responses:
        "200":
          description: Admitted
          content:
            application/json:
              schema: {$ref: "#/components/schemas/Ticket"}
          links:
            scanAgain:
              operationId: scanTicket
              parameters: {ticket: "$response.body#/id"}
        "409":
          description: Already used
          content:
            application/json:
              schema:
                type: object
                required: [code]
                properties:
                  code: {type: string, const: already_used}
components:
  schemas:
    Id: {type: string, minLength: 1}
    Ticket:
      type: object
      additionalProperties: false
      required: [id, order, used]
      properties:
        id: {$ref: "#/components/schemas/Id"}
        order: {$ref: "#/components/schemas/Id"}
        used: {type: boolean}
```

A client can use `components.schemas.Ticket` to validate the response shape. Both Boolean values satisfy the `used` property schema. A dedicated success schema could constrain it to `true`, and a test can check that response directly. Establishing a transition from a previously unused record still requires the initial state and the record identity. [Schemas][oa-schema] · [Responses][oa-responses]

#### What changed between Swagger and OpenAPI

| Decision | Swagger 2.0 | OpenAPI 3.x | Consequence for 0.1 |
|---|---|---|---|
| Location of inputs | Path, query, header, body or form data. Body and form data are mutually exclusive. | Separate `requestBody` with content by media type. Parameters support cookies. 3.2 also supports an entire `querystring` parameter. | A named input needs a location, encoding and presence rule. |
| Reusable definitions | `definitions`, `parameters`, `responses` and `securityDefinitions` | `components` holds schemas, parameters, request bodies, responses, links and other objects. | Reusing a schema preserves shape. Contract checks and their applicability require their own mapping. |
| Type vocabulary | A subset of JSON Schema Draft 4 with Swagger additions | 3.0 uses an extended subset with `nullable`. 3.1 and 3.2 use dialects built on JSON Schema 2020-12. | Modern schemas are closer to `model.types`. Local references, dialect and format behavior still need checking. |
| Response alternatives | Status codes and `default` with operation-level media settings | Exact codes, status ranges and `default`, with per-response media types and headers. 3.2 adds `itemSchema` for sequential media. | One result type can hold a union or a list. Status, representation and stream framing require separate choices. |
| Related interactions | Operations and descriptive documentation | Links can pass values. Callbacks describe related provider requests. Webhooks describe incoming requests independent of a particular call. | A link can carry a value, while a scenario states who acts next and what they expect. |

[Swagger fields][sw-root] · [Swagger schema][sw-schema] · [OpenAPI 3.0][oa30] · [3.1][oa31] · [3.2 parameters][oa-param] · [Media types][oa-media] · [Components][oa-components] · [Callbacks][oa-callback] · [Webhooks][oa-webhook]

OpenAPI security requirements can express alternatives among schemes, conjunctions within a requirement and OAuth or OpenID Connect scopes. For other schemes, 3.2 also permits role names. The product role `staff` may correspond to a claim, a local permission or a human responsibility. Deciding which scheme conveys it affects client behavior. [Security requirements][oa-security]

### GraphQL, September 2026

A field on the mutation root is the closest match for `scanTicket`. The following schema excerpt assumes a service with an existing query root. A union makes the expected refusal a domain outcome a client can select. GraphQL distinguishes input objects from output objects. If another action accepted a whole `Ticket`, a translation would also need an input representation, even if the fields matched exactly. [Input and output types][gql-io] · [Arguments][gql-fields] · [Unions][gql-unions]

```graphql
type Ticket { id: ID!, order: ID!, used: Boolean! }
type AlreadyUsed { code: String! }
union ScanResult = Ticket | AlreadyUsed
type Mutation { scanTicket(ticket: ID!): ScanResult! }
```

The client chooses the representation for each outcome.

```graphql
mutation Scan($id: ID!) {
  scanTicket(ticket: $id) {
    __typename
    ... on Ticket { id used }
    ... on AlreadyUsed { code }
  }
}
```

- **Shape.** This request omits `order`, which the complete 0.1 `Ticket` requires. The response is a projection. A second call that needs the ticket ID depends on selecting `id` in the first. GraphQL's built-in `ID` accepts string and integer inputs subject to coercion. The local `Id` requires a nonempty string. [Selection sets][gql-select] · [ID][gql-id]
- **Errors.** Here `AlreadyUsed` appears in `data`. Another service could report it through an execution error. Execution errors may accompany partial data and have a response path. Request errors prevent execution. Matching only the presence of `errors` misses the modeled refusal. [Execution results][gql-response] · [Errors][gql-errors]
- **Order.** Top-level mutation fields execute serially. Two aliases can use the same supplied variable. GraphQL's argument language provides literals and variables, with no binding to an earlier sibling's returned field. To use the actual returned ID, the client can issue a second operation or invoke a server-defined operation covering the whole case. [Mutation execution][gql-mutation] · [Variables][gql-vars]
- **Presence.** A non-null argument without a default is required. An omitted input object member can select a default, while an explicit `null` has its own coercion rules. The nearest 0.1 comparison is a supplied literal, since a story may intentionally leave arguments open. [Required arguments][gql-required] · [Input coercion][gql-coerce]

### Arazzo 1.1.0

Arazzo describes how to use operations from source descriptions. This workflow assumes the duplicate presentation occurs. Save the OpenAPI example above as `openapi.yaml` alongside the workflow to resolve its source reference. The test deliberately asks for two observations on the first response and two on the second. [Sources][ar-source] · [Workflow][ar-flow] · [Step][ar-step]

```yaml
arazzo: 1.1.0
info: {title: Duplicate admission, version: "1"}
sourceDescriptions:
  - {name: tickets, type: openapi, url: ./openapi.yaml}
workflows:
  - workflowId: duplicateScan
    inputs:
      type: object
      required: [ticket]
      properties:
        ticket: {type: string, minLength: 1}
    steps:
      - stepId: admit
        operationId: scanTicket
        parameters:
          - {name: ticket, in: path, value: $inputs.ticket}
        successCriteria:
          - condition: $statusCode == 200
          - condition: $response.body#/used == true
        outputs:
          admitted: $response.body
      - stepId: scan
        operationId: scanTicket
        parameters:
          - {name: ticket, in: path, value: "$steps.admit.outputs.admitted#/id"}
        successCriteria:
          - condition: $statusCode == 409
          - condition: "$response.body#/code == 'already_used'"
        outputs:
          reason: $response.body#/code
    outputs:
      ticket: $steps.admit.outputs.admitted
      rejection: $steps.scan.outputs.reason
```

**A duplicate is an action failure and a successful test step.** The second step succeeds when the server returns the expected `409` and code. Reporting any `409` as success would also accept an unrelated conflict. The first step additionally tests `used == true` on the returned representation. Persistence remains a separate question that could be tested with a subsequent read. [Criteria][ar-criteria] · [Runtime expressions][ar-runtime]

The response schema and the workflow criteria catch different errors. The schema column reports local validation of sample JSON bodies against the OpenAPI block. The last column applies the published Arazzo rules to the expressions above. Arazzo's simple string comparison ignores case, while JSON Schema `const` requires the same value. [Simple conditions][ar-simple] · [Constant values][js-const]

| Response | OpenAPI body schema | Arazzo criteria for this step |
|---|---|---|
| First scan, `200` with `id`, `order` and `used: false` | Pass | Fail. The ticket must show as used. |
| First scan, `200` with `id` and `used: true`, missing `order` | Fail. A required field is missing. | Pass. The expressions check status and `used`. |
| Second scan, `409` with `code: already_used` | Pass | Pass |
| Second scan, `409` with `code: ALREADY_USED` | Fail. The literal differs. | Pass under simple equality. |
| Second scan, `409` with `code: other_conflict` | Fail | Fail |

#### Workflow outputs and control flow

1. Arazzo can name several workflow and step outputs, each selected with an expression or selector. The workflow exports both the ticket and the refusal reason. In 0.1 the flow exports the value of `admit`. The failed `scan` supplies no result. A single 0.1 result can still be a structured object with many fields.
2. Arazzo defines what happens when criteria pass or fail, including transfer, termination and bounded retries. A 0.1 `when` is text. A later step can use a guarded result under the identical guard. Evaluating that condition at runtime requires an interpretation. [Success actions][ar-success] · [Failure actions][ar-failure] · [Guard check](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/domain/links.rs#L119)
3. Arazzo 1.1 adds AsyncAPI sources alongside OpenAPI and Arazzo. It has step timeouts, send/receive intent, correlation and explicit dependencies. References to another step's outputs also imply dependencies. A send step completes on send. A business acknowledgment needs its own observation. A 0.1 story can record that observation as another step and specify the expected outcome. [1.0.1 sources][ar-old] · [1.1 step dependencies][ar-deps] · [Asynchronous criteria][ar-async]

## Contracts and reuse

An action signature answers which values cross the call boundary. A 0.1 `contract` can contribute part of that signature, permissions, a service, or shared rules and failures. The compiler resolves one `extends` parent, then `with` groups, then local fields. Names in `inputs` and `errors` merge. Repeated assignments must agree. Each inherited check applies once. The source export preserves references, and the action index exposes the resolved declaration. [Contract rules](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#shared-action-contracts) · [Resolver](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/contracts.rs#L100) · [Round-trip test](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tests/contracts.rs#L102)

### How the examples divide the work

| Use | Definitions | Example | What becomes common |
|---|---:|---|---|
| Parent signature | 8 | [Kubernetes `deploymentControl`](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/main.yaml#L16) | Pause and resume take the same deployment key and operator role, return `Deployment` and declare opposite changes locally. |
| Input group | 3 | [Compose `invocation`, `display` and `container`](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/docker-compose/main.yaml#L14) | A CLI action selects just the flags it accepts. |
| Checks, optionally with inputs | 2 | [Compose `projectFlags` and `upCompatibility`](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/docker-compose/main.yaml#L20) | Project flag conflicts and `up` compatibility rules apply to selected consumers. |
| Signature, check and error mapping | 1 | [pandas `nullableLogic`](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/pandas/main.yaml#L11) | AND, OR and XOR share scalar validation and `TypeError`. Each operation adds its own rule for missing values. [Cases](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/pandas/main.yaml#L2955) |

Of the 66 actions using contracts, 25 use only `extends`, 40 use both forms and one uses only `with`. All 41 uses of `with` occur in Compose. All 14 contracts stand on their own in this collection. The compiler also supports contract composition, illustrated by the separate Redis reuse fixture. [Compose actions](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/docker-compose/main.yaml#L3130) · [Redis fixture](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tools/reuse/redis/main.yaml#L7)

The most informative pair is `validateUp` and `cli.up`. One is a query returning `Valid`. The other is a command returning `ExitCode`. Both include `upCompatibility`, which contributes **15 inputs and nine checks**. The query maps `negative_wait_timeout` to the shared `up-timeout` rule. A scenario supplies only `wait-timeout` and contrasts −1 with zero. Both literals are valid integers. The distinction is behavioral. [Contract](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/docker-compose/main.yaml#L36) · [Validation query and cases](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/docker-compose/main.yaml#L660) · [Command](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/docker-compose/main.yaml#L3448)

That example explains the restriction on `with`. A group can supply inputs, checks and errors. A shared kind, result, role list or service travels through `extends`. A consumer cannot silently change the shared rule by setting `checks: []`. That setting removes the declaring flow's defaults and retains product, feature and contract checks. [Inheritance test](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tests/contracts.rs#L78) · [Conflict tests](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tests/contracts.rs#L141)

### How closely the names match

| Term used elsewhere | Semantics in that language | Fit for the two 0.1 mechanisms |
|---|---|---|
| Smithy trait and mixin | A trait annotates a shape. A mixin copies members and traits into another shape of the same kind. Operation mixins can share errors and only `Unit` input/output. | A structure mixin resembles shared inputs. Reusing `deploymentControl` as an operation mixin would lose its typed input and output. [Traits][sm-traits] · [Mixins][sm-mix] · [Operation restriction][sm-opmix] |
| TypeSpec operation `is` and spread | `is` reuses parameters, return type and decorators. `...CommonParams` contributes parameters. Templates can specialize the operation. | The closest syntactic pair to `extends` and `with`. Inherited check IDs and error-to-check mappings are additional 0.1 semantics. [Operations][ts-ops] · [Model composition][ts-model] |
| RAML resource type and trait | A resource type supplies resource structure. Parameterized traits supply method properties through `is`. Merge rules give local scalar values precedence. | Resembles reusable groups of options or responses. Conflicting values in 0.1 fail compilation. [Resource types and traits][raml] · [Merge algorithm][raml-merge] |
| AsyncAPI operation and message traits | Operation traits exclude action, channel, messages and traits. Message traits exclude payload and traits. The target retains its own properties during merge. | A precedent for restricting which fields a reusable group may supply. The permitted fields differ. [Operation traits][aa-ot] · [Message traits][aa-mt] · [Merge][aa-merge] |
| OpenAPI components and JSON Schema `allOf` | Components provide reusable definitions. `allOf` requires an instance to satisfy every subschema. | A schema intersection constrains values. Resolving action fields and propagating named checks is a separate operation. [Components][oa-components] · [Intersection][js-allof] |
| GraphQL fragment and interface | A fragment shares a selection of fields. An interface specifies fields implementing types must provide. | A fragment reuses a client's requested shape. An interface establishes conformance. Neither term by itself communicates the propagation of action rules. [Fragments][gql-fragments] · [Interfaces][gql-interfaces] |
| Arazzo component and reusable object | Components hold input schemas, parameters and success or failure actions. A reusable object references one of these declarations. | Good correspondence for a common parameter or response-handling policy. Arazzo actions govern workflow control. [Components][ar-components] · [Reusable objects][ar-reuse] |

Version 0.1 called this construct a **shared action contract**. The current term, **action template**, makes clear which declarations can inherit these fields. `signature` fits the eight plain parents but omits the role of shared checks. `fragment` captures reuse, particularly the three Compose input groups, yet its GraphQL meaning concerns selections. `trait` has different meanings in Smithy, RAML and AsyncAPI. At the declaration site, `extends` selects *one parent signature* and `with` adds *groups of inputs, checks and errors*.

Reuse also happens at a larger scale. A workspace module can supply features, contracts and a model. In the Kubernetes workspace both products share `parseLabels` and its `invalid` error. One product stops before fetching metrics. The other passes the parse error to the authorizer. Each product supplies its own role and consequence. A shared interface alone would describe only the common parser. [Module](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/workspaces/kubernetes/modules/labels.yaml#L8) · [kubectl](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/workspaces/kubernetes/kubectl/main.yaml#L25) · [API server](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/workspaces/kubernetes/apiserver/main.yaml#L25)

## Other standards and languages

### Values, presence and errors

| Reference | What it can express | Consequence for a 0.1 model |
|---|---|---|
| [JSON Schema 2020-12][js-core] | Reusable schemas, value constraints, composition and object member presence. `required` controls presence. The property's type controls whether `null` is a value. | `model.types` supplies local definitions. A required field inside a supplied object is checked even when the calling step leaves other top-level parameters unspecified. [Presence][js-required] · [Types][js-type] |
| [JSON Pointer, RFC 6901][pointer] | A path selects one location in a JSON value, with escapes for `/` and `~`. | A 0.1 `path` traverses a **schema** during checking. `/items/0/id` can be well typed even when a particular response contains an empty array. [Path selection](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/domain/links.rs#L34) |
| [HTTP Problem Details, RFC 9457][problem] | A problem type URI identifies a class of failure. The body can carry detail, an occurrence identifier and problem-specific fields. | `already_used` could map to a problem type plus data such as the first scan time. The local error code links to a rule. A translator needs a separate payload definition. [Type][problem-type] · [Extensions][problem-ext] |
| [WSDL 2.0][wsdl-op] | An interface operation references ordinary and fault messages within an exchange pattern. Bindings supply message formats and protocols. Endpoints locate services. | A 0.1 service names a responsibility. A WSDL translation also needs a message exchange pattern, typed faults and a binding to describe an endpoint. [Bindings][wsdl-binding] · [Endpoints][wsdl-endpoint] |

Two layers use schemas inside this repository. CDDL defines the syntax of the specification document. Build-time generation produces the editor grammar and the JSON Schema that checks the document. The product author separately supplies JSON Schemas for domain values. The Rust compiler validates those schemas, checks local references, enables format validation and checks literal arguments and expected results. [Source grammar](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/schema/spec.cddl#L1) · [Generation](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/README.md#change-the-grammar) · [Domain validation](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/domain.rs#L12) · [Validator options](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/lib.rs#L190)

Reference compatibility is deliberately narrower than proving that every possible value of one schema satisfies another. Named endpoints preserve type identity. Inline fields support equal schemas and limited primitive widening, such as integer to number. Static navigation supports declared properties, local references, `allOf` and homogeneous arrays. Optional-field presence, array bounds and general union narrowing remain runtime or author questions. [Compatibility implementation](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/domain/links.rs#L34) · [Schema references][js-ref] · [Format vocabularies][js-format]

The runner's `reuse-workspace` example calls its first step `omitted`. Its actual binding is `clean: {value: null}`. The model deliberately includes null in `Clean`. Dropping that binding would make the scenario less specific. For a wire format, omission, a present null, a defaulted value and an unknown string can each have different semantics. [Runner case](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/github-actions-runner/main.yaml#L978) · [Clean schema](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/github-actions-runner/model.yaml#L48)

### Remote calls, streams and events

| Reference | Native behavior | How it changes the example |
|---|---|---|
| [gRPC][grpc] and [Protocol Buffers, proto3][proto] | Unary, client-streaming, server-streaming and bidirectional methods. A call has a final status and can have a deadline. Protobuf tracks field numbers and presence. | A unary `scanTicket` needs request and reply messages and an error mapping. An array of tickets is one finite value. A ticket stream also needs ordering, termination and cancellation behavior. [RPC lifecycle][grpc-life] · [Errors][grpc-errors] · [Field presence][proto-presence] |
| [AsyncAPI 3.1.0][aa-op] | Application-relative `send` and `receive` operations on channels, payloads, headers, protocol bindings, correlation and optional replies. | A consumer receiving a Redis stream entry may change pending state. Message direction and state mutation are independent. The 0.1 command captures the effect. AsyncAPI can describe the channel, message and reply. [Messages][aa-message] · [Replies][aa-reply] · [Correlation][aa-correlation] |
| [CloudEvents 1.0.2][ce] | The event envelope has `source`, `id`, `specversion` and `type`. The pair `source` and `id` identifies a distinct event. | Two deliveries can carry the same identity. The product still defines the consequence of a duplicate, a stale revision or a conflicting payload. [Event identity][ce-id] |

In Redis, two groups acknowledge one pending entry. The first `ackAndDelete` expects `[2]`. The second expects `[1]`. A final history read expects `[]`. An event envelope can identify the delivered message, and AsyncAPI can describe where it travels. The product check explains why the entry stays readable after the first acknowledgment and disappears after the second. [Redis case](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/redis/main.yaml#L2203)

The Matchday tutorial models a different duplicate rule. Two deliveries of revision 42 yield `applied` and `duplicate`. The fan should see 2–1 within five seconds and receive one announcement. A monitoring system needs timestamps for acceptance and visibility to evaluate that metric. A workflow step timeout measures the interval a runner waits for a step. [Score update](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tutorial/matchday/main.yaml#L132) · [Fan-visible metric](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tutorial/matchday/main.yaml#L150) · [Arazzo timeout][ar-timeout]

### Workflow execution, state and tests

| Reference | What drives behavior | Where 0.1 gives different information |
|---|---|---|
| [Open Workflow DSL 1.1.0][ow-task] | Tasks transform input and output, export context, branch, fork, listen and retry. A call can target an OpenAPI operation. | A 0.1 step may be a sentence or a partial call. Execution requires an implementation, complete arguments, evaluated conditions and a termination policy. [Call][ow-oa] · [Export][ow-export] · [Fork][ow-fork] · [Retry][ow-retry] |
| [W3C SCXML 1.0][scxml] | Events and guards enable transitions. A state chart can specify nested or parallel states and executable transition content. | `Ticket.used` records a field transition for one keyed record. Turning it into a state machine requires initial states, event selection and behavior for other transitions. [Parallel states][sc-parallel] · [Interpreter][sc-engine] |
| [Gherkin with Cucumber][gherkin] | A scenario gives context, stimulus and observable outcomes. Step definitions execute the steps. Scenario Outlines repeat them over examples. | The second scan translates naturally to a `Then` assertion. A binding must supply the first scan, retain its ticket ID and observe the rejection. 0.1 already records the typed dependency and the source of the rule. [Steps][gh-steps] · [Assertions][gh-then] · [Outlines][gh-outline] |

The pandas `reject-duplicate-account` scenario illustrates a retry that changes its input. The first join expects `MergeError`. An engineer investigates, a later call receives the corrected table and the flow returns an audit. A blind retry of the first request would repeat the defective join. A runnable translation needs the correction event and the source of the corrected table. [pandas scenario](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/pandas/main.yaml#L1017)

### Versioning and change review

The `format` field selects the 0.1 grammar and document kind. A product's optional `revision` identifies a revision of that product. A workspace resolves selected modules in each product's scope. The Rust API exposes a portable source, an indexed view, reachable actions and reverse impact for a flow. `note` and `lock` govern source reconciliation. These facilities help reviewers locate consumers and preserve authored decisions. [Format](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#format-version) · [Workspace](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#workspaces-and-modules) · [Impact](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/graph.rs#L26) · [Locks](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/FORMAT.md#human-notes-and-locks)

Compatibility across releases needs its own test. Smithy documents compatibility rules for changing operation shapes. Protobuf ties binary compatibility to field numbers and wire types. GraphQL exposes deprecation information through introspection. An OpenAPI Overlay can target document nodes with JSONPath and change, copy or remove content. A successfully compiled 0.1 snapshot tells a reviewer that its own references resolve. Comparing two snapshots requires a decision about which published consumers and behaviors count as compatible. [Smithy evolution][sm-evolution] · [Protobuf changes][proto-wire] · [GraphQL deprecation][gql-deprecate] · [Overlay 1.2.0][overlay]

## One HTTP operation and three product rules

The repository includes a real Swagger 2.0 import. The pinned Kubernetes description has **588 paths, 838 definitions and 1,175 operation IDs**. Comparing IDs with `examples/kubernetes/coverage.tsv` gives an exact match. Of those rows, 23 explicitly link to reviewed product checks. That count measures links recorded by the study. It gives no estimate of how much behavior the tests exercise. [Pinned Swagger document][kube-api] · [Inventory](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/coverage.tsv) · [Study](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/PHASES.md#kubernetes)

Consider `patchAppsV1NamespacedDeployment`. It accepts `PATCH /apis/apps/v1/namespaces/{namespace}/deployments/{name}`. The path parameters and patch body are required. Five query parameters are optional. The operation lists five request media types. Both `200` and `201` return a Deployment, and `401` describes an unauthorized request. A single inventory row links this operation to three distinct checks. [Inventory row](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/coverage.tsv#L545)

| Product action | What the operator means | What the product checks |
|---|---|---|
| `patchTemplate` | Change the selected container's image | A matching ReplicaSet may be reused even if its generated hash differs. [Update template](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/main.yaml#L668) |
| `pauseDeployment` | Hold rollout while editing | The controller suspends progress estimates during the pause. [Pause](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/main.yaml#L899) |
| `resumeDeployment` | Continue a paused rollout | With a progress deadline, the progression condition is updated before rollout continues. [Resume](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/examples/kubernetes/main.yaml#L932) |

The importer copies definitions, rewrites local references into `$defs`, combines path and operation parameters, derives a result from successful response schemas and preserves HTTP metadata under `model.notes.interfaces`. It maps a declared `401` to an unauthorized case. For the PATCH above, `200` and `201` yield the same result type. Recovering the status distinction requires the retained response metadata. [Import logic](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tools/expand.py#L440) · [Metadata and negative cases](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tools/expand.py#L84)

The import also exposes a naming trap. The script classifies GET as a query except when Kubernetes labels the operation `connect`. Nine GET operations in this document carry that label. OpenAPI 3.2 additionally uses the field `query` for the HTTP method `QUERY`. In 0.1 the distinction between query and command concerns state effects. A converter needs a policy for mapping method and product semantics. [Classification](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tools/expand.py#L479) · [OpenAPI method field][oa-query]

## What survives translation

| Direction | Directly available | Additional decisions |
|---|---|---|
| 0.1 → Smithy or TypeSpec | Resolved names, named arguments, result shape, error names and documentation | Operation-specific structures, valid identifiers, required members, error payloads, service boundaries and protocol bindings |
| 0.1 → Swagger or OpenAPI | Candidate operation IDs, value constraints, examples and known failure cases | Which actions are remote, paths, methods, locations, encoding, requiredness, statuses, authentication, pagination and streaming |
| Swagger or OpenAPI → 0.1 | Operation descriptions, parameter and response schemas, examples, security declarations and available links | Product roles and goals, a domain result across variants, whether the action mutates state, record identity, which failure rule applies and which sequence users actually follow |
| 0.1 ↔ GraphQL | Candidate fields, arguments, value types and selected data paths | Input versus output types, nullability, selected fields per request, connection shapes, subscription streams and domain errors versus execution errors |
| 0.1 → Arazzo | Ordered `perform` and `use` steps, literal bindings, value paths, expected examples and the selected export | Source operation references, complete requests, evaluation of prose guards and checks, response selectors, credentials and recovery behavior |
| Arazzo → 0.1 | Ordered paths through the workflow, operation references, inputs, criteria and output dependencies | Which path represents the story, how to express retries or branches, which outputs to expose together and what happens to asynchronous dependencies |
| 0.1 → executable acceptance tests | Actor, story, initial context, step IDs, checks, expected values and error codes | Fixtures, control or API adapters, observation points, clocks and repeatable setup and cleanup |

### Four distinctions a translation must preserve

1. **Declaration and invocation.** `inputs: {ticket: Id}` declares a parameter. `inputs: {ticket: {step: admit, path: /id}}` binds a value at one call site. A partial example leaves the API's required parameters undecided.
2. **Type and value.** `result: Ticket` names the action's result type. `returns: admit` selects a value-producing step. `expect: {result: …}` supplies a concrete example for a call. Arazzo `outputs` gives names to selected values. Renaming all four to `output` would obscure which job each performs.
3. **Business failure and test success.** `already_used` is a domain error. HTTP `409` is a possible representation. The duplicate-scan test succeeds only for the intended refusal. A command may still leave a record in the desired state after a retry.
4. **Evidence and enforcement.** A source-backed check makes a claim reviewable. The compiler checks references, roles and value compatibility. A running test establishes what the implementation did for a particular case. Concurrent scans and atomic admission require a separate concurrency case.

## Method and verification

This comparison uses the checked-in `idle-spec/0.1` grammar, compiler and 15 `examples/*/main.yaml` products at `6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9`. The tutorial, workspace and reuse fixture illustrate specific features outside the counts. External editions are identified in their sections. Living language references were read on 19 December 2026. [Grammar](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/schema/spec.cddl) · [Compiler entry points](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/src/lib.rs#L40)

- **Counts.** For each product, count contract definitions and their direct consumers in `Spec::state()`. Count resolved actions in `Spec::actions()` and distinct flows, checks and steps in `Spec::view()`. Count each declared call once, including calls to a shared action in different steps. Compare its bound names with the target's resolved inputs. A prior-result binding has a `step` key. A later call is a `perform` or `use` after the step named by `returns`.
- **Compiler checks.** The scan experiments used isolated copies of Eventbrite. Each trial started from the original portable document. Run the commands below in a checkout of `6c01eed` to check the examples and exercise the relevant compiler tests. [Data flow tests](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tests/dataflow.rs) · [Contract tests](https://github.com/idleai/spec/blob/6c01eed2bf343ed370b2afd23e87e3303b4aea947f9702a5ab656cbbdf69cfc9/tests/contracts.rs)
- **External examples.** The Swagger, OpenAPI and Arazzo YAML blocks passed the published structural schemas. The sample response bodies were checked against the example's JSON Schema constraints. The Smithy and GraphQL excerpts and Arazzo condition outcomes were reviewed against the language specifications. The HTTP binding and responses are hypothetical. Actual server behavior and workflow execution remain untested. [Swagger 2.0 schema][schema-sw] · [OpenAPI 3.2 schema with its base dialect][schema-oa] · [Arazzo 1.1 schema][schema-ar]

```sh
cargo run --locked -- check examples
cargo run --locked -- check tutorial/matchday
cargo run --locked -- check workspaces/kubernetes
cargo test --locked --test contracts --test dataflow
```

[smithy]: https://smithy.io/2.0/spec/service-types.html#operation
[sm-resource]: https://smithy.io/2.0/spec/service-types.html#resource-lifecycle-operations
[sm-inline]: https://smithy.io/2.0/spec/idl.html#inline-input-output-shapes
[sm-error]: https://smithy.io/2.0/spec/type-refinement-traits.html#error-trait
[sm-read]: https://smithy.io/2.0/spec/behavior-traits.html#readonly-trait
[sm-idempotent]: https://smithy.io/2.0/spec/behavior-traits.html#idempotent-trait
[sm-http]: https://smithy.io/2.0/spec/http-bindings.html#http-trait
[sm-auth]: https://smithy.io/2.0/spec/authentication-traits.html#auth-trait
[sm-traits]: https://smithy.io/2.0/spec/model.html#traits
[sm-mix]: https://smithy.io/2.0/spec/mixins.html#mixins
[sm-opmix]: https://smithy.io/2.0/spec/mixins.html#operation-mixins
[sm-evolution]: https://smithy.io/2.0/guides/evolving-models.html#updating-operations
[sw-op]: https://spec.openapis.org/oas/v2.0.html#operation-object
[sw-param]: https://spec.openapis.org/oas/v2.0.html#parameter-object
[sw-response]: https://spec.openapis.org/oas/v2.0.html#response-object
[sw-root]: https://spec.openapis.org/oas/v2.0.html#swagger-object
[sw-schema]: https://spec.openapis.org/oas/v2.0.html#schema-object
[sw-history]: https://swagger.io/docs/specification/v3_0/about/#what-is-swagger
[oas-index]: https://spec.openapis.org/oas/
[oa30]: https://spec.openapis.org/oas/v3.0.4.html#schema-nullable
[oa31]: https://spec.openapis.org/oas/v3.1.2.html#schema-object
[oa-op]: https://spec.openapis.org/oas/v3.2.1.html#operation-object
[oa-param]: https://spec.openapis.org/oas/v3.2.1.html#parameter-object
[oa-responses]: https://spec.openapis.org/oas/v3.2.1.html#responses-object
[oa-schema]: https://spec.openapis.org/oas/v3.2.1.html#schema-object
[oa-components]: https://spec.openapis.org/oas/v3.2.1.html#components-object
[oa-link]: https://spec.openapis.org/oas/v3.2.1.html#link-object
[oa-expression]: https://spec.openapis.org/oas/v3.2.1.html#runtime-expressions
[oa-media]: https://spec.openapis.org/oas/v3.2.1.html#media-type-object
[oa-callback]: https://spec.openapis.org/oas/v3.2.1.html#callback-object
[oa-webhook]: https://spec.openapis.org/oas/v3.2.1.html#oas-webhooks
[oa-security]: https://spec.openapis.org/oas/v3.2.1.html#security-requirement-object
[gql-io]: https://spec.graphql.org/September2026/#sec-Input-and-Output-Types
[gql-fields]: https://spec.graphql.org/September2026/#sec-Field-Arguments
[gql-select]: https://spec.graphql.org/September2026/#sec-Selection-Sets
[gql-id]: https://spec.graphql.org/September2026/#sec-ID
[gql-coerce]: https://spec.graphql.org/September2026/#sec-Input-Objects.Input-Coercion
[gql-required]: https://spec.graphql.org/September2026/#sec-Required-Arguments
[gql-errors]: https://spec.graphql.org/September2026/#sec-Errors
[gql-response]: https://spec.graphql.org/September2026/#sec-Execution-Result
[gql-mutation]: https://spec.graphql.org/September2026/#sec-Mutation
[gql-vars]: https://spec.graphql.org/September2026/#sec-Language.Variables
[gql-fragments]: https://spec.graphql.org/September2026/#sec-Language.Fragments
[gql-interfaces]: https://spec.graphql.org/September2026/#sec-Interfaces
[gql-unions]: https://spec.graphql.org/September2026/#sec-Unions
[gql-deprecate]: https://spec.graphql.org/September2026/#sec-Schema-Introspection.Deprecation
[ar-flow]: https://spec.openapis.org/arazzo/v1.1.0.html#workflow-object
[ar-source]: https://spec.openapis.org/arazzo/v1.1.0.html#source-description-object
[ar-step]: https://spec.openapis.org/arazzo/v1.1.0.html#step-object
[ar-runtime]: https://spec.openapis.org/arazzo/v1.1.0.html#runtime-expressions
[ar-criteria]: https://spec.openapis.org/arazzo/v1.1.0.html#criterion-object
[ar-success]: https://spec.openapis.org/arazzo/v1.1.0.html#success-action-object
[ar-failure]: https://spec.openapis.org/arazzo/v1.1.0.html#failure-action-object
[ar-deps]: https://spec.openapis.org/arazzo/v1.1.0.html#step-dependencies-and-execution-order
[ar-async]: https://spec.openapis.org/arazzo/v1.1.0.html#defining-success-for-asynchronous-steps
[ar-components]: https://spec.openapis.org/arazzo/v1.1.0.html#components-object
[ar-reuse]: https://spec.openapis.org/arazzo/v1.1.0.html#reusable-object
[ar-timeout]: https://spec.openapis.org/arazzo/v1.1.0.html#stepTimeout
[ar-old]: https://spec.openapis.org/arazzo/v1.0.1.html#source-description-object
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
[schema-sw]: https://spec.openapis.org/oas/2.0/schema/2017-08-27
[schema-oa]: https://spec.openapis.org/oas/3.2/schema-base/2026-11-12
[schema-ar]: https://spec.openapis.org/arazzo/1.1/schema/2026-04-15
[ar-simple]: https://spec.openapis.org/arazzo/v1.1.0.html#simple-conditions
[js-const]: https://json-schema.org/draft/2020-12/json-schema-validation#name-const
[kube-api]: https://raw.githubusercontent.com/kubernetes/kubernetes/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/api/openapi-spec/swagger.json
[oa-query]: https://spec.openapis.org/oas/v3.2.1.html#path-item-query
