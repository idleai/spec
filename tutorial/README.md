# Write a product spec by hand

A barista scans a paid receipt. The register times out. The barista scans it again. When the customer opens their loyalty card, how many stamps should they see?

You’ll build **Coffee Card** from a blank file, expanding the small example in the [README](../README.md#author-a-product). Start with a sentence you could read to the café owner. By the end, a developer can trace both scans and a tester can predict what should appear on the card.

You can write the whole spec with a text editor. To check your work, use a checkout of this repository, stable Rust 1.89 or later and a native linker. You can work through the tutorial without an application, a database or an inference service.

| If you want to… | Start here |
|---|---|
| Turn a conversation into a first draft | [1. Decide what counts as success](#1-decide-what-counts-as-success) |
| Give a step typed inputs, a result and a state change | [3. Choose what to remember](#3-choose-what-to-remember) |
| Write examples that expose mistakes | [6. Make the retry concrete](#6-make-the-retry-concrete) |
| Connect a screen to the behavior | [9. Add a web screen](#9-add-a-web-screen) |
| Adapt the method to another product | [10. Review the spec with someone else](#10-review-the-spec-with-someone-else) |

The finished [main.yaml](coffee-card/main.yaml), [model.yaml](coffee-card/model.yaml) and [web.yaml](coffee-card/web.yaml) are available for comparison. All shell commands below run from the repository root. Work in a new directory so you can compare your version with the finished files.

```sh
mkdir my-coffee
```

## 1. Decide what counts as success

Suppose the café owner says, “Give a stamp whenever we scan a receipt.” Taken literally, that gives two stamps after the timeout. Before naming any fields, ask the owner to walk through the incident. A good follow-up is “Would the answer change if the second scan were a different purchase?”

For this exercise, we’ll make these product decisions.

| Question | Decision |
|---|---|
| What earns a stamp? | A paid order earns one stamp on the member’s card. A repeat scan of that order on that card earns no extra stamp. |
| What identifies a repeat? | The same card ID and order ID, even if the register sends a new request. |
| What if the first reply disappears? | The credit survives. A retry returns the current count. |
| What if payment is still pending? | The register reports `unpaid`. The card keeps its previous entries. |
| Who can tell whether it worked? | The barista sees the count. The member can reopen the card and read the credited order IDs. |

Write down examples **before** choosing types. Each row starts independently. The list in the last column is what the member should see on a fresh read.

| Card C7 starts with | What the barista scans | Expected replies from the service | Card C7 ends with |
|---|---|---|---|
| `[]` | Paid A42, then A42 again | `1`, then `1`, even if the first reply never reaches the register | `[A42]` |
| `[A42]` | Unpaid A43 | `unpaid` | `[A42]` |
| `[A42]` | Paid A43 | `2` | `[A42, A43]` |

The last two rows differ in one fact, the payment status. That makes them useful for catching a rule that accidentally rejects every second purchase.

Keep the scope small. A card already exists, the payment system knows which orders are paid and the scans happen in sequence. Leave refunds, redemption, simultaneous scans and using the same receipt on another card for a later conversation. Record an open question if one of those decisions would change what you write today.

## 2. Write a flow in ordinary language

Save this entire block as **`my-coffee/main.yaml`**.

```yaml
format: idle-spec/0.1/product
product:
  name: Coffee Card
  purpose: Give regulars one stamp for each paid order.
  roles:
    barista: A staff member who scans receipts.
    member: A customer who can view their own card.

features:
  loyalty:
    goal: Keep the right stamp count even when a receipt is scanned twice.
    flows:
      earn-stamp:
        as: barista
        story: Scan a receipt and tell the member their stamp count.
        steps:
          - scan: Scan the paid receipt.
          - retry: Scan it again after the register loses the reply.
        checks:
          one-per-order: The second scan leaves the member's stamp count unchanged.
```

Read the file aloud from the outside in.

- **Format** tells the compiler how to read the file. `idle-spec/0.1` is the version and `product` is the [document kind](../FORMAT.md#format-version). Use the same header for every product you write in this version.
- **Product** names the thing you are describing and explains why it exists. A role is a participant with a distinct responsibility. Here the barista scans and the member reads.
- **Feature** groups work around a goal. Ask what the customer should be able to rely on after the work is done.
- **Flow** tells one story from a role’s point of view. `as: barista` refers to a key in `product.roles`.
- **Steps** record the order of events. Each dash starts a new step. `scan` and `retry` are local names you can refer to later.
- **Checks** state what a reviewer could find wrong. “The second scan leaves the count unchanged” gives a reviewer something to measure. “Handle retries correctly” leaves the decision open.

Use spaces for indentation. In this guide each level adds two spaces. Align `checks` with `steps` because both belong to the flow. Quote a sentence if it contains a colon followed by a space. Keep identifiers short and stable so you can revise the wording without changing callers.

Run this command now and again after each numbered section that changes files.

```sh
cargo run --locked -- check my-coffee
```

The summary should show **1 feature, 1 flow and 0 actions**. This is a valid spec. You can stop here for a first conversation with the café owner. The command checks the structure of the file and the references inside it. It never runs a register or evaluates a sentence.

There’s a hole in this draft. A register that never gives *any* stamps would leave the count unchanged on a retry. We need to say what the first scan does and show that the credit was saved.

## 3. Choose what to remember

Start with the question a later step must answer. If the only stored value were a count of `1`, could you tell whether A42 had already earned credit? Keeping the credited order IDs lets you answer that question and derive the count from the length of the list.

Create **`my-coffee/model.yaml`** with this content. The compiler will read the file once you connect it to `main.yaml` in section 4.

```yaml
types:
  CardId: {type: string, minLength: 1}
  OrderId: {type: string, minLength: 1}
  StampCount: {type: integer, minimum: 0}
  Card:
    type: object
    required: [id, orders]
    additionalProperties: false
    properties:
      id: {$ref: '#/$defs/CardId'}
      orders:
        type: array
        items: {$ref: '#/$defs/OrderId'}
        uniqueItems: true

storage:
  resources: [Card]
  keys: {Card: [id]}
```

Read this as a sketch of one card, `{id: C7, orders: [A42]}`.

- `CardId` and `OrderId` both hold nonempty strings. Giving them different names lets the compiler catch a **reference** that passes a card ID where an order ID belongs. A literal like `C7` satisfies either string schema. The compiler needs more information to distinguish those literals.
- `StampCount` accepts zero. It rejects negative numbers and strings such as `"1"`.
- `Card` must have both fields. `orders` may be empty. `uniqueItems: true` rejects an example result containing the same ID twice. It cannot make a running register enforce that rule.
- Inside a JSON Schema, `$ref: '#/$defs/OrderId'` reuses a named type. Quote the reference so YAML keeps the `#`. In a flow or action, write just `OrderId`.
- `storage` says that the product keeps cards and identifies each one by `id`. The next step uses this key to identify the card to update.

A separate model file starts directly with `types` or another model field. The `model` key belongs in `main.yaml`. For a tiny product you can also [put the model inline](../FORMAT.md#shared-model).

## 4. Turn one scan into an action

The register performs the same operation twice. Give one scan a name and a result. Then a second flow can call it twice with the same arguments. We’ll use `earn-stamp` for the user’s goal, `scan` for the step and `stampOrder` for the operation the product provides.

**Replace all of `my-coffee/main.yaml`** with this version. This is the only whole-file replacement in the tutorial.

```yaml
format: idle-spec/0.1/product
product:
  name: Coffee Card
  purpose: Give regulars one stamp for each paid order.
  roles:
    barista: A staff member who scans receipts.
    member: A customer who can view their own card.

model: {file: model.yaml}

features:
  loyalty:
    goal: Keep the right stamp count even when a receipt is scanned twice.
    flows:
      earn-stamp:
        as: barista
        story: Scan a receipt and tell the member their stamp count.
        inputs: {card: CardId, order: OrderId}
        returns: scan
        steps:
          - scan:
              perform: stampOrder
              inputs:
                card: {input: card}
                order: {input: order}
              expect: {check: one-per-order}
        checks:
          one-per-order:
            when: The order is paid.
            expect: Append the order ID only if it is new to this card. Return the number of credited orders.
            basis: proposed
          paid-only:
            when: The order is unpaid.
            expect: Reject the receipt and leave the card unchanged.
            basis: proposed
        actions:
          stampOrder:
            kind: command
            allow: [barista]
            inputs: {card: CardId, order: OrderId}
            result: StampCount
            errors: {unpaid: paid-only}
```

Follow one value through the file. The flow accepts an `order` of type `OrderId`. In the `scan` step, the left side of `order: {input: order}` names the action parameter. The right side names the value supplied to this flow. The action’s `inputs` declare what it accepts. The step’s `inputs` tell the reader where those arguments come from.

`stampOrder` is a **command** because a successful scan can change a card. Its `allow` list limits `perform` to a barista. The step inherits the flow’s role. The action returns a `StampCount`, and `returns: scan` makes that step’s result available to a caller of `earn-stamp`.

Two places use the word `expect`. Under `checks`, write a sentence describing a rule. On a call, `expect: {check: one-per-order}` selects an applicable rule by ID. The command inherits both checks from its declaring flow. Its `errors` map connects the service’s `unpaid` code to the `paid-only` rule.

### Identify the record that changes

Append these lines to **`my-coffee/main.yaml`**, preserving the leading spaces. Align `changes` with `errors` under `stampOrder`.

```yaml
            changes:
              - entity: Card
                target: {input: card}
                field: orders
                add: {input: order}
                when: The order is paid and its ID is absent from this card.
```

Read the change back to the owner. Find the card by its ID. If the order is paid and new to that card, add the order ID to the list. Both `input` references here name **command inputs**. The compiler checks `card` against the stored key type and `order` against the array’s element type. The `when` sentence records the condition the implementer must enforce.

Run the check command again. Expect **1 feature, 1 flow and 1 action**. We’ll put the retry back in section 6, once we have a way to inspect the card.

## 5. Let the member check the saved card

The register could return `1` while saving nothing. Give the member an independent way to inspect the result.

Append this block to **`my-coffee/main.yaml`** after a blank line. Align `inspect-card` with `earn-stamp`, six spaces in from the left. For the next three sections, each new flow goes at this same level.

```yaml
      inspect-card:
        as: member
        story: Open my card to see which orders earned stamps.
        inputs: {card: CardId}
        returns: read
        steps:
          - read:
              perform: readCard
              inputs: {card: {input: card}}
              expect: {success: true}
        checks:
          history:
            expect: Return the member's card with all credited order IDs, oldest first.
            basis: proposed
        actions:
          readCard:
            kind: query
            allow: [member]
            inputs: {card: CardId}
            result: Card
```

`readCard` is a **query**. It reads the card and leaves it unchanged. The step expects success, and `returns: read` exports the entire `Card` so a caller can inspect its fields. The `history` check defines the order of the list because the examples below compare exact arrays.

A member can call the query. Knowing that a person is a member still leaves the question of *which* card belongs to them. The application must verify ownership. These examples assume the member owns C7.

**Checkpoint** — 1 feature, 2 flows and 2 actions. The query has a different purpose, role and result from the command. Giving it its own flow also keeps the payment checks off the query.

## 6. Make the retry concrete

Return to the first row of the table. You know the starting card, the receipt number, both replies and what a later read should show. Write those values into one example.

Append to **`my-coffee/main.yaml`**.

```yaml
      retry-after-timeout:
        as: barista
        story: Retry a scan after the first credit succeeds but its reply is lost.
        when: The member owns empty card C7 and order A42 is paid.
        steps:
          - open:
              as: member
              use: inspect-card
              inputs: {card: {value: C7}}
              expect: {result: {id: C7, orders: []}}
          - first:
              use: earn-stamp
              inputs: {card: {step: open, path: /id}, order: {value: A42}}
              expect: {result: 1}
          - retry:
              use: earn-stamp
              inputs: {card: {step: open, path: /id}, order: {value: A42}}
              expect: {result: 1}
          - verify:
              as: member
              use: inspect-card
              inputs: {card: {step: open, path: /id}}
              expect: {result: {id: C7, orders: [A42]}}
```

Follow the calls from left to right. Each `use` leads to a flow. Inside that flow, `perform` reaches the action.

```text
retry-after-timeout
├── open    → inspect-card → readCard    → {id: C7, orders: []}
├── first   → earn-stamp   → stampOrder  → 1
├── retry   → earn-stamp   → stampOrder  → 1
└── verify  → inspect-card → readCard    → {id: C7, orders: [A42]}
```

| Step | Where the data comes from | Why it matters |
|---|---|---|
| `open` | The literal `C7` picks the card. The member reads it through `inspect-card`. | An empty starting card makes the first result predictable. |
| `first` | `{step: open, path: /id}` selects the ID from the earlier `Card` result. The receipt is the literal `A42`. | The service credits one order. Its reply is lost on the way to the register. |
| `retry` | The register still knows the original card and receipt. It can resend both without knowing the first result. | The count stays at one. A second credit would break the rule. |
| `verify` | The member reads the original card again. | The stored list has one entry for A42, even after a fresh read. |

Use `input` for a parameter of the current flow, `step` for a result from an earlier call and `value` for a specific example. A missing argument leaves the value unspecified. Writing `{value: null}` supplies an actual null and requires a type that accepts it.

The `open` step can see the result that `inspect-card` exports. Its internal step `read` is private to that flow. The two `as: member` overrides show when the customer participates in the barista’s story.

**Checkpoint** — 1 feature, 3 flows and 2 actions. The four calls reuse the work you already described.

## 7. Write the failure and verify what survives

Start with a nonempty card. If the application accidentally clears the history on failure, a test starting with an empty card would miss it.

Append to **`my-coffee/main.yaml`**.

```yaml
      reject-unpaid:
        as: barista
        story: Try an unpaid receipt and check that the existing stamp survives.
        when: The member's card C7 contains only A42 and order A43 is unpaid.
        steps:
          - refuse:
              perform: stampOrder
              inputs: {card: {value: C7}, order: {value: A43}}
              expect: {error: unpaid}
          - verify:
              as: member
              use: inspect-card
              inputs: {card: {value: C7}}
              expect: {result: {id: C7, orders: [A42]}}
```

This time, call `stampOrder` directly. The action declares the error. A `use: earn-stamp` call exposes the flow’s checks and exported result, but it does not automatically expose its action’s error codes.

The failed `refuse` call has no result to pass on. The member already knows the card ID, so the final query can still look it up. The `when` sentence gives this example its own starting state. Flows do not run in file order.

**Checkpoint** — 1 feature, 4 flows and 2 actions.

### Choose the most useful outcome

A call can have at most one `expect`. Pick the form that would best expose the mistake you’re concerned about.

| What you know | What to write |
|---|---|
| The exact answer for these inputs | `expect: {result: 1}` |
| A named rule that applies to the call | `expect: {check: one-per-order}` |
| The specific error the action must report | `expect: {error: unpaid}` |
| Only whether the call completes successfully | `expect: {success: true}` or `expect: {success: false}` |

A successful query can return the Boolean value `false`. Express that with `expect: {result: false}`. Use `success: false` when the invocation itself fails. When you need to check both a reply and saved state, follow the call with a read, as you did above.

## 8. Try a different purchase

Imagine a broken implementation that always returns `1` for paid orders and only remembers the first receipt. It would do well on our examples so far.

Write a fifth flow called `credit-next-order` before opening the answer. Start with the same card and receipt as `reject-unpaid`. Change just the payment status. Predict the count and the complete list the member should see. Reuse `earn-stamp` and `inspect-card`.

<details>
<summary>Compare your flow with one possible answer</summary>

Append this block to **`my-coffee/main.yaml`** if you have not already written the fifth flow.

```yaml
      credit-next-order:
        as: barista
        story: Give the same member credit for a second purchase.
        when: The member's card C7 contains only A42 and order A43 is paid.
        steps:
          - credit:
              use: earn-stamp
              inputs: {card: {value: C7}, order: {value: A43}}
              expect: {result: 2}
          - verify:
              as: member
              use: inspect-card
              inputs: {card: {value: C7}}
              expect: {result: {id: C7, orders: [A42, A43]}}
```

The difference between the two A43 cases lives in `when`. The order ID identifies a purchase whose payment status the service can look up. If your real product takes a payment status as an argument, give it a type and bind it explicitly in each example.

</details>

Check your work. The summary should now end with **1 feature, 5 flows and 2 actions**. You have a complete product spec that can be read without a screen. You can [go straight to review](#10-review-the-spec-with-someone-else).

### Test your understanding by breaking the spec

Try each edit separately. Run `cargo run --locked -- check my-coffee` and undo the edit before the next experiment.

| Edit | What to expect | What it tells you |
|---|---|---|
| In `earn-stamp`, pass `order: {input: card}` to `stampOrder`. | The compiler expects `OrderId` and finds `CardId`. | A named reference retains its type even when both types accept strings. |
| In `retry-after-timeout`, change the first `path: /id` to `path: /number`. | Unknown field. | A pointer must follow a field defined in the schema. |
| In `reject-unpaid`, change `perform: stampOrder` to `use: earn-stamp`. | Unknown error on the flow call. | Only the action declares `unpaid`. |
| In `retry-after-timeout`, change the retry result to `-1`. | Invalid expected result for `StampCount`. | A literal must satisfy the result schema. |
| Change that same result to `2`. | The compiler accepts it. | Two is a valid count. A reviewer or a running test must catch the contradiction with the one-stamp rule. |

For the third edit, look for `reject-unpaid.refuse error: unknown reference unpaid`. Read the message from left to right. Find the flow `reject-unpaid`, then its step `refuse`, then the error code in `expect`. Check which declaration owns the code. Here, restoring `perform: stampOrder` fixes the reference.

If the file stops parsing after you paste a flow, check its indentation first. The flow ID lines up with `earn-stamp`. A step ID follows a dash inside `steps`. Each flow, action and check ID must be unique within its own group across the product. Step IDs only need to be unique within a flow, which is why several flows can have a `verify` step.

## 9. Add a web screen

This part is optional. Suppose a designer wants to know how a member can tell that a receipt counted once. We can map the existing `inspect-card` flow to a screen and give the designer a concrete inspection.

**First**, append a top-level `context` section to **`my-coffee/model.yaml`**. Align it with `storage`.

```yaml
context:
  activeCard: {type: CardId, supplied_by: The signed-in member's card selector.}
```

**Next**, create **`my-coffee/web.yaml`** with this content.

```yaml
platform: web
flows:
  view-history:
    title: Check my stamp history
    visits:
      - screen: card
    implements:
      inspect-card: {read: 1}

screens:
  card:
    title: My coffee card
    regions:
      - {id: order-list, name: Credited orders, parent: viewport}
    controls: []
    checks:
      - ref: order-list
        given: The barista scanned paid order A42 twice on an empty card.
        probe: Open the card and count the rows for A42.
        expect: A42 appears once.
    bindings:
      - action: readCard
        inputs: {card: activeCard}
```

**Finally**, append this block to **`my-coffee/main.yaml`**. Start `platforms` at the left edge, aligned with `features`.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
```

Read the mapping in three passes.

1. `visits` lists the screens in order. The entry under `implements` connects the `read` step of `inspect-card` to visit **1**. A second visit would need a `via` entry explaining how the member got there.
2. A binding without a control runs a query on screen load. It supplies every action input from a named context slot of the same type. Here the card selector supplies `activeCard`. A button that performs a command would need a control.
3. The screen check points to the `order-list` region, gives the tester a starting state and tells them what to inspect. A correct card can still render the same row twice. This inspection catches a different mistake from the earlier query check.

Run the compiler again. The feature, flow and action counts stay the same. Compare the files with the finished example.

```sh
cargo run --locked -- check my-coffee
cargo run --locked -- check tutorial/coffee-card
```

## 10. Review the spec with someone else

Give a colleague the spec and ask them to play the barista. You play the member. For each row of the [opening table](#1-decide-what-counts-as-success), write down the starting card, the barista’s reply and the member’s final view separately. Compare answers. If you disagree, find the first step where your predictions diverge and revise that sentence or binding.

Then ask someone to invent an implementation that satisfies your examples but breaks the promise. For instance, a register might compare a scan only with the *last* receipt. Try A42, A43, then A42 again, all paid, on an empty card. Write a sixth flow on your own. The final count should be `2` and the saved order IDs should still be `[A42, A43]`. This exposes a bug that two consecutive scans of A42 would miss.

### Say how you know

All three Coffee Card rules use `basis: proposed` because we chose the behavior for a fictional product. When documenting an existing product, keep the evidence close to the rule.

| What you have | What to record |
|---|---|
| A design decision | Use `basis: proposed`. Capture a disputed assumption in a `note` on the flow. |
| A result you reproduced | Use `basis: observed`. Describe the starting state, action and visible result precisely enough to repeat. |
| A published requirement | Use `basis: documented`. Add a source under `model.sources` with a title, a URL and the check ID in `supports`. See [Eventbrite’s admission rule](../examples/eventbrite/main.yaml#L292-L299) and [its source](../examples/eventbrite/model.yaml#L169-L176). |
| Implementation or test lines | Put [direct links](../FORMAT.md#direct-source-links) on the relevant declaration. Pin the revision and line range. A documented check still needs its source entry. |

If you later use the reconciler, [human notes and locks](../FORMAT.md#human-notes-and-locks) let you keep a decision’s rationale or protect a reviewed declaration. A hand-written spec works without either field.

### Choose where a new rule belongs

- **Another step** fits when the same participant or a collaborator continues the current story. Add a **flow** when a case needs its own starting state, expected failure or reusable result.
- **Another action** fits when the product offers a distinct operation. All three receipt scenarios call the same command. Changing the inputs or outcome is often enough.
- **Another feature** fits when the user’s goal changes. Spending stamps on a free coffee would be a new goal. A feature can list existing flows in `uses`. A step calls one of them with `use`.
- **A shared rule** belongs at the narrowest level that covers every intended action. A flow’s checks apply to its own actions by default. Use [action contracts](../FORMAT.md#shared-action-contracts) when a group of actions across flows shares a signature or a rule. Use [workspace modules](../FORMAT.md#workspaces-and-modules) when several products need the same declarations.

### Take the method to your product

Copy these prompts into your working notes. Fill them in with one person who uses the product before you reach for the [format reference](../FORMAT.md).

```text
Who is trying to do what?
What must already be true?
What do they do first, and which detail identifies the thing they act on?
What reply would they see? What would still be true if they opened it again?
Which single fact could change the answer?
What must stay unchanged on failure?
Which part did we observe, which part is documented, and which part did we decide?
What would we have to run to tell whether the implementation agrees?
```

### Try it on an existing command-line tool

When the product already exists, start with one decision a user needs to make. For Docker Compose, ask “If I fix the timeout, will this command succeed?” Work from a specific revision so another reader can check your answer.

1. Read the [two timeout cases](../examples/docker-compose/main.yaml#L670-L706). With default flags, `-1` fails and `0` passes. With conflicting flags, `0` exposes the next error. Write down which flags stayed fixed in each comparison.
2. Inspect [the shared input type](../examples/docker-compose/main.yaml#L36-L42). The timeout accepts an integer so the spec can describe someone entering `-1`. Restricting the input type to nonnegative values would make the rejection case impossible to write.
3. Follow [the rule’s links](../examples/docker-compose/main.yaml#L78-L87) and compare the [implementation probe](../tools/probes/wait_timeout.go). The links tell you where to inspect the decision. The probe shows how to exercise it.

A useful first draft lets a reader predict an outcome and name a way it could be wrong. Start with that one promise. Add types, links and screens as they help someone make or verify a decision.
