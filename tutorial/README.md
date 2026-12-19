# Write a product spec by hand

Marta is on the train home. She opens **Matchday**, a service for following live European football scores. Lisbon Athletic and Rotterdam Union are level at 1–1. In the 68th minute, Lisbon take the lead. The page flashes **2–1**. Then the train enters a tunnel.

When Marta reconnects, the score is **1–1** again. Did the page load an old score, or was the goal ruled out?

You’ll write Matchday’s spec from a blank file. Start with what Marta sees. Add a field or a rule each time you find a question the current draft can’t answer. By the end you’ll be able to tell a correction from a delayed message, explain what to display offline and check both the live list and the match page.

The European Clubs Cup, teams and match reports are fictional. You can write the spec with a text editor. To check it, use a checkout of this repository, stable Rust 1.89 or later and a native linker. No live feed or running website is required.

| Where you are | What you’ll write |
|---|---|
| [First draft](#1-start-with-the-fan) | A role, a goal, a flow and a check in one file |
| [Reading a match](#2-decide-what-a-score-must-tell-you) | A typed score and a query that returns it |
| [Choosing a match](#4-add-the-live-list) | Two queries sharing rules and a result passed from one call to another |
| [Reporting a goal](#6-let-the-feed-change-one-match) | A command that identifies the right match and updates its score |
| [Recovering the connection](#8-bring-marta-back-online) | Corrections, late messages, conditional steps and a fresh read |
| [Full time](#10-blow-the-final-whistle) | An exercise with a worked answer |
| [Checking the screens](#11-connect-the-live-list-to-the-match-page) | A web journey, typed bindings and a timed inspection |

Run all commands from the repository root. Work in `my-matchday/` so you can compare your files with the finished [main.yaml](matchday/main.yaml), [model.yaml](matchday/model.yaml) and [web.yaml](matchday/web.yaml).

```sh
mkdir my-matchday
```

## 1. Start with the fan

Ask Marta what she would look for first. “How long have they played, and who’s winning?” That’s enough for a first draft.

Save this block as **`my-matchday/main.yaml`**.

```yaml
format: idle-spec/0.1/product
product:
  name: Matchday
  purpose: Help fans follow live European football scores.
  roles:
    fan: Someone following a match.

features:
  live-scores:
    goal: See the current score without refreshing the page.
    flows:
      show-score:
        as: fan
        story: Open a match and follow the score as play continues.
        steps:
          - read: Look at the match clock and both teams’ scores.
        checks:
          score-line: At 67 minutes, show Lisbon Athletic 1–1 Rotterdam Union.
```

Read it from the outside in.

- `format` identifies the [version and document kind](../FORMAT.md#format-version). This file describes one product.
- `product` tells us why Matchday exists. A role names a participant. `as: fan` refers to the role above.
- The `live-scores` feature groups work around a goal. The `show-score` flow tells one story about reaching it.
- Each item under `steps` has a local name. Later we’ll connect `read` to a screen.
- `score-line` gives a reviewer something they can get wrong. Swap the teams or show 2–1 and the example fails.

Use two spaces for each level in this guide. Keep `checks` aligned with `steps` because both belong to the flow. Choose IDs that can stay the same when you rewrite the sentences.

Run this command after every checkpoint.

```sh
cargo run --locked -- check my-matchday
```

**Checkpoint** — 1 feature, 1 flow, 0 actions. This is already a valid spec. The compiler checks structure and references. It can’t tell who scored.

The first draft has a problem. A page frozen at 67 minutes would keep showing the right numbers after the goal was ruled out. Marta still needs to know what happened in the tunnel.

## 2. Decide what a score must tell you

Write the match as a sequence of deliveries before picking a data structure. Give the competition the ID `EC` and the fixture the ID `M17`. The provider assigns each new report for that match a higher **revision**. A retry carries the original revision.

| What happens | Incoming revision | What the service does | What Marta sees |
|---|---:|---|---|
| Marta opens the match | 41 | Read the current score | 67′ · 1–1 |
| Lisbon score | 42 | Accept the new score | 68′ · 2–1 · Goal |
| The feed repeats the message | 42 | Acknowledge the duplicate | Still 2–1, no second announcement |
| The connection drops | — | Keep accepting feed updates | 2–1 · Reconnecting |
| The goal is ruled out after review | 43 | Accept the correction | Still offline |
| An old goal message arrives | 42 | Reject the late update | Still offline |
| Marta reconnects | — | Read revision 43 | 70′ · 1–1 · Goal ruled out |
| The match ends | 60 | Remove it from the live list | The saved match link shows FT · 1–1 |

Two facts make the design easier. The provider sends the **whole current score** with every report. Each revision belongs to one match. We can therefore accept a newer report even after missing several, and ignore an older one even if it contains more goals.

Create **`my-matchday/model.yaml`**. Start directly with `types`.

```yaml
types:
  CompetitionId: {type: string, minLength: 1}
  MatchId: {type: string, minLength: 1}
  Goals: {type: integer, minimum: 0}
  Score:
    type: object
    required: [revision, status, clock, home, away, notice]
    additionalProperties: false
    properties:
      revision: {type: integer, minimum: 1}
      status: {enum: [live, finished]}
      clock: {type: string, minLength: 1}
      home: {$ref: '#/$defs/Goals'}
      away: {$ref: '#/$defs/Goals'}
      notice: {enum: [null, goal, goal-ruled-out]}
```

Each field answers a different question.

| Field | Why keep it? |
|---|---|
| `revision` | Distinguishes the 1–1 Marta saw before the goal from the 1–1 after review. |
| `status` | Tells the live list whether to include the match. |
| `clock` | Carries the provider’s display text, such as `68′`, `90+4′` or `FT`. Two reports can have the same clock. |
| `home`, `away` | Keep the two totals separate. Either can be zero. |
| `notice` | Explains the current report. An explicit `null` clears the previous notice. |

`required` makes a missing notice different from a notice whose value is null. `additionalProperties: false` catches extra fields such as a misspelled `hom`. The quoted `$ref` reuses the `Goals` schema. The quotes keep YAML from treating the `#` as a comment.

We’re following a match already in play through full time. Leave scheduling, abandoned matches, penalty shootouts and competing data providers for another design conversation. The next section connects the model to the product.

## 3. Give the match page a query

The match page needs a way to ask for the current score. Match numbers can repeat across competitions, so a caller needs both IDs. We’ll also name the feed as a second participant. The feed can report a goal. A fan can read it.

**Replace all of `my-matchday/main.yaml`** with the following. This is the only whole-file replacement. The 67th-minute example will return as a concrete call in section 5.

```yaml
format: idle-spec/0.1/product
product:
  name: Matchday
  purpose: Help fans follow live European football scores.
  roles:
    fan: Someone following a match.
    feed: The provider that reports scores and corrections.

model: {file: model.yaml}

features:
  live-scores:
    goal: See the current score without refreshing the page.
    flows:
      show-score:
        as: fan
        story: Open a match and follow the score as play continues.
        inputs: {competition: CompetitionId, match: MatchId}
        returns: read
        steps:
          - read:
              perform: readScore
              inputs:
                competition: {input: competition}
                match: {input: match}
              expect: {check: score-line}
        checks:
          score-line:
            expect: Return the clock, both goal totals and the notice from one revision.
            basis: proposed
        actions:
          readScore:
            kind: query
            allow: [fan]
            inputs: {competition: CompetitionId, match: MatchId}
            result: Score
```

Trace `match` through the file. The flow’s `inputs` declare the parameters a caller can supply. On the step, the left side of `match: {input: match}` names the action parameter. The right side pulls the value from the current flow. The action’s own `inputs` give the compiler the type to expect.

`readScore` is a **query** because reading leaves the score unchanged. The `read` step inherits `as: fan`, which satisfies `allow: [fan]`. The compiler checks the roles on `perform` calls. The running service still has to enforce permissions.

The action returns a `Score`. Writing `returns: read` exports that step’s result to callers of `show-score`. Without it the flow could still describe a visit, but another flow couldn’t use the value it read.

The sentence under `checks` defines a rule. On the call, `expect: {check: score-line}` selects that rule by ID. A rule about one revision matters here. Showing the corrected 1–1 beside the old “Goal” notice would mislead Marta even though the numbers were right.

**Checkpoint** — 1 feature, 1 flow, 1 action.

## 4. Add the live list

Marta usually starts on the competition page. To choose a match she needs team names, the score and a stable way to open the right row. The full list can change order while she’s looking at it.

**First**, append this type to **`my-matchday/model.yaml`**. Align `Match` with `Score`, two spaces in. The team names stay with the fixture when the score changes.

```yaml
  Match:
    type: object
    required: [competition, id, homeTeam, awayTeam, score]
    properties:
      competition: {$ref: '#/$defs/CompetitionId'}
      id: {$ref: '#/$defs/MatchId'}
      homeTeam: {type: string, minLength: 1}
      awayTeam: {type: string, minLength: 1}
      score: {$ref: '#/$defs/Score'}
```

**Next**, compare the reads and the future write. A tick means the action needs that group of rules.

| Action | Read the latest score as a fan | Identify one existing match by both IDs |
|---|:---:|:---:|
| List the live matches in a competition | ✓ | |
| Open one match | ✓ | ✓ |
| Publish a score | | ✓ |

Each column is a reason to share a [contract](../FORMAT.md#shared-action-contracts). Insert the next block in **`my-matchday/main.yaml`** between `model` and `features`. Start `contracts` at the left edge.

```yaml
contracts:
  fanRead:
    kind: query
    allow: [fan]
    checks:
      current-score:
        expect: For each match shown, use its latest accepted revision.
        basis: proposed
  byMatch:
    inputs: {competition: CompetitionId, match: MatchId}
    checks:
      known-match:
        when: There is no match with this ID in this competition.
        expect: Report an unknown match and leave all scores unchanged.
        basis: proposed
    errors: {unknown_match: known-match}
```

**Finally**, find `readScore:` under `actions:` at the bottom of **`main.yaml`**. Keep the `actions:` line. Replace `readScore:` and everything below it with the following block. The first line has ten spaces. The new flow `list-live` has six, just like `show-score`.

```yaml
          readScore:
            extends: fanRead
            with: [byMatch]
            result: Score

      list-live:
        as: fan
        story: Find the matches still in play in one competition.
        inputs: {competition: CompetitionId}
        returns: list
        steps:
          - list:
              perform: listLive
              inputs: {competition: {input: competition}}
              expect: {check: live-only}
        checks:
          live-only:
            expect: List each live match in this competition once. Remove finished matches.
            basis: proposed
        actions:
          listLive:
            extends: fanRead
            inputs: {competition: CompetitionId}
            result: 'Match[]'
```

Read the two declarations side by side.

- `extends: fanRead` supplies the query kind, the fan role and the `current-score` rule to both actions. Use `extends` for one parent signature.
- `with: [byMatch]` adds both inputs, a check and an error to `readScore`. A `with` group can supply these to a command too. It can’t impose a kind, result, service or permission list.
- `listLive` only needs a competition. It returns an array of matches. Quote `'Match[]'` so the brackets stay in the type name.

The list and detail page can disagree for a good reason. If a goal arrives between the two reads, the second read should be newer. Our first concrete case will hold the revision fixed so we can spot a disagreement that really is a mistake.

**Checkpoint** — 1 feature, 2 flows, 2 actions.

## 5. Open the match Marta selected

Append this flow to **`my-matchday/main.yaml`**. Align `open-from-board` with `list-live`. We’ll make M17 the sole live match so the first row has a predictable meaning.

```yaml
      open-from-board:
        as: fan
        story: Select the Lisbon match from the live scores.
        when: M17 is the only live match in EC and the score stays at revision 41.
        returns: open
        steps:
          - board:
              use: list-live
              inputs: {competition: {value: EC}}
              expect:
                result:
                  - competition: EC
                    id: M17
                    homeTeam: Lisbon Athletic
                    awayTeam: Rotterdam Union
                    score: {revision: 41, status: live, clock: 67′, home: 1, away: 1, notice: null}
          - open:
              use: show-score
              inputs:
                competition: {step: board, path: /0/competition}
                match: {step: board, path: /0/id}
              expect:
                result: {revision: 41, status: live, clock: 67′, home: 1, away: 1, notice: null}
```

Follow the calls and values.

```text
open-from-board
├── board → list-live → listLive → one Match
│   ├── /0/competition → EC
│   └── /0/id          → M17
└── open → show-score → readScore(EC, M17) → 67′ · 1–1 · revision 41
```

`perform` calls an action. `use` calls a flow and sees its exported result. The `board` step gets the array that `list-live` exports. Its private step `list` is out of scope here. `returns: open` passes the final score out through another level.

| Binding | Where the value comes from |
|---|---|
| `{value: EC}` | A literal for this example. The compiler checks it against the destination schema. |
| `{input: match}` | A named parameter of the current flow. |
| `{step: board, path: /0/id}` | A field in the result of an earlier call. The [JSON Pointer](../FORMAT.md#1-bind-inputs-and-export-a-result) starts at array index zero. |

The compiler can check the type of `/0/id`. It can’t guarantee the list has a first row. The `when` sentence explains why it does here. In the real interface, keep the IDs of the row Marta chose even if another match jumps to the top.

**Checkpoint** — 1 feature, 3 flows, 2 actions. This is a useful stopping point for a read-only product. Try changing `/0/id` to `/0/competition`. Both IDs are strings, but the compiler knows that a `CompetitionId` cannot fill a `MatchId` parameter. Undo the edit.

## 6. Let the feed change one match

Back to the 68th minute. A feed message arrives with `home: 2` and `away: 1`. If the same message arrives twice, adding one goal each time would leave Marta looking at 3–1. If a review overturns the goal, keeping the largest total would leave her looking at 2–1 forever.

We need to replace the whole score when a newer revision arrives. Before writing a command, decide what every comparison means. First look up the competition and match together. An unknown pair gets `unknown_match`. For a known match, use this table.

| Incoming report compared with stored score | Reply to the feed | Stored score |
|---|---|---|
| Higher revision | `applied` | Replace with the full incoming score |
| Same revision, identical fields | `duplicate` | Unchanged |
| Same revision, different fields | `revision_conflict` error | Unchanged |
| Lower revision | `stale` error | Unchanged |

Append this block to **`my-matchday/model.yaml`**. `Receipt` is the final entry under `types`. Start `storage` and `services` at the left edge.

```yaml
  Receipt: {enum: [applied, duplicate]}

storage:
  resources: [Match]
  keys: {Match: [competition, id]}

services:
  scores: Keep the latest accepted score for each match.
```

The successful replies form a small type. A duplicate is a successful acknowledgement. The feed can stop retrying. A conflicting report needs attention, so it gets an error code.

The two fields in `storage.keys` form a **compound key**. Imagine another competition also has a match called M17. Updating every M17 would put a Lisbon goal on someone else’s scoreboard.

Append a second feature to **`my-matchday/main.yaml`**. Align `score-updates` with `live-scores`, two spaces from the left.

```yaml
  score-updates:
    goal: Keep the score correct through retries, corrections and late deliveries.
    uses: [show-score]
    flows:
      publish-score:
        as: feed
        story: Report a complete score for an existing match.
        inputs: {competition: CompetitionId, match: MatchId, score: Score}
        returns: send
        steps:
          - send:
              perform: publishScore
              inputs:
                competition: {input: competition}
                match: {input: match}
                score: {input: score}
        checks:
          newer:
            when: The revision is higher than the stored revision.
            expect: Replace the entire score and return applied, even after a gap or a disallowed goal.
            basis: proposed
          repeat:
            when: The revision and all score fields match the stored score.
            expect: Return duplicate without changing the score or announcing another goal.
            basis: proposed
          conflict:
            when: The revision matches but any score field differs.
            expect: Reject the update and preserve the stored score.
            basis: proposed
          late:
            when: The revision is lower than the stored revision.
            expect: Reject the update and preserve the stored score.
            basis: proposed
        actions:
          publishScore:
            kind: command
            service: scores
            allow: [feed]
            with: [byMatch]
            inputs: {score: Score}
            result: Receipt
            errors: {revision_conflict: conflict, stale: late}
            changes:
              - entity: Match
                target:
                  keys:
                    competition: {input: competition}
                    id: {input: match}
                field: score
                set: {input: score}
                when: The match exists and the incoming revision is higher.
```

Read this declaration in three passes.

1. **Who can write?** `publishScore` is a command owned by the `scores` service. Only the `feed` role may perform it. It shares `byMatch` with the fan’s query. It has its own result and permissions.
2. **What can happen?** The action inherits the four checks of its declaring flow. Its two local errors point at `conflict` and `late`. The contract adds `unknown_match` and its check. The successful replies come from `Receipt`.
3. **What changes?** `target.keys` maps the command’s `competition` and `match` inputs to the stored fields `competition` and `id`. The `set` operand takes the complete `Score` from the command. The compiler checks the key fields and the value type. The service must enforce the `when` condition.

There are two ways to reuse a flow. The feature’s `uses: [show-score]` includes the existing read in this second goal. It adds no step. A step with `use: show-score` actually calls it.

**Checkpoint** — 2 features, 4 flows, 3 actions. Try removing the `competition` line inside `target.keys`. You should see `Incomplete target for Match`. Restore it.

## 7. Make one goal arrive twice

The provider sent revision 42. Matchday saved it, but the acknowledgement got lost. The provider sends exactly the same report again. Ask two people what success means. The provider wants to know whether to retry. Marta wants one goal announcement and the right score.

Append the following to **`my-matchday/main.yaml`**. Align `goal-twice` with `publish-score`, six spaces in. Each remaining flow in the tutorial goes at this level.

```yaml
      goal-twice:
        as: fan
        story: Watch Lisbon take the lead while the provider retries its delivery.
        when: EC match M17 is open at 1–1, revision 41, and the fan is connected.
        steps:
          - goal:
              as: feed
              use: publish-score
              inputs:
                competition: {value: EC}
                match: {value: M17}
                score: {value: {revision: 42, status: live, clock: 68′, home: 2, away: 1, notice: goal}}
              expect: {result: applied}
          - retry:
              as: feed
              use: publish-score
              inputs:
                competition: {value: EC}
                match: {value: M17}
                score: {value: {revision: 42, status: live, clock: 68′, home: 2, away: 1, notice: goal}}
              expect: {result: duplicate}
          - watch:
              use: show-score
              inputs: {competition: {value: EC}, match: {value: M17}}
              expect:
                result: {revision: 42, status: live, clock: 68′, home: 2, away: 1, notice: goal}
        checks:
          one-goal:
            when: The fan stays connected.
            expect: Show 2–1 within five seconds of accepting the goal. Announce it once without a reload.
            basis: proposed
            metric: {from: score-accepted, to: score-visible, maxSeconds: 5}
```

The first two calls use `as: feed` because another participant acts during Marta’s story. The last step reads as the fan again. It checks the saved score independently. A service that returned both acknowledgements but forgot to save the goal would fail that read in a running test.

The five-second target is a **proposed product decision**. Start timing when Matchday accepts the report. Stop when Marta sees 2–1. The interval excludes any delay before the provider reported the goal. `metric` records our chosen measurement fields. The compiler neither starts a timer nor counts announcements. We’ll give a tester a way to check those in section 11.

**Checkpoint** — 2 features, 5 flows, 3 actions. Try changing the final `home` to `3`. It compiles because three is a valid total. A reviewer comparing the two deliveries with the read should catch the extra goal. Restore `2`.

## 8. Bring Marta back online

Marta’s train enters the tunnel. The feed can still reach Matchday. A review rules out Lisbon’s goal. The provider sends revision 43 followed by a delayed copy of revision 42.

Pause before writing. Which score should Matchday keep? What can the phone honestly show while it’s offline? What must Marta see to understand why a goal disappeared?

Append this flow to **`my-matchday/main.yaml`**.

```yaml
      recover-correction:
        as: fan
        story: Reconnect after Lisbon’s goal is ruled out and an old update arrives late.
        when: EC has one live match, M17. Both the service and the fan have 2–1 at revision 42.
        steps:
          - disconnect: Lose the connection on the match page.
          - overturn:
              as: feed
              use: publish-score
              inputs:
                competition: {value: EC}
                match: {value: M17}
                score: {value: {revision: 43, status: live, clock: 70′, home: 1, away: 1, notice: goal-ruled-out}}
              expect: {result: applied}
          - delayed:
              as: feed
              perform: publishScore
              inputs:
                competition: {value: EC}
                match: {value: M17}
                score: {value: {revision: 42, status: live, clock: 68′, home: 2, away: 1, notice: goal}}
              expect: {error: stale}
          - board:
              when: The connection is back.
              use: list-live
              inputs: {competition: {value: EC}}
              expect:
                result:
                  - competition: EC
                    id: M17
                    homeTeam: Lisbon Athletic
                    awayTeam: Rotterdam Union
                    score: {revision: 43, status: live, clock: 70′, home: 1, away: 1, notice: goal-ruled-out}
          - reopen:
              when: The connection is back.
              use: show-score
              inputs:
                competition: {step: board, path: /0/competition}
                match: {step: board, path: /0/id}
              expect:
                result: {revision: 43, status: live, clock: 70′, home: 1, away: 1, notice: goal-ruled-out}
        checks:
          offline:
            expect: Label the last score as reconnecting until a fresh read succeeds.
            basis: proposed
          explain-correction:
            expect: Show 1–1 with a goal ruled out notice on both the list and the match page.
            basis: proposed
```

Follow the three participants separately.

```text
                          Feed delivery       Saved score       Marta’s screen
Before the tunnel                              2–1  #42          2–1
Connection drops                               2–1  #42          2–1  Reconnecting
Goal ruled out            #43 → applied        1–1  #43          2–1  Reconnecting
Delayed goal              #42 → stale          1–1  #43          2–1  Reconnecting
Connection returns                             1–1  #43          1–1  Goal ruled out
```

**Why does the delayed step use `perform`?** The `stale` code belongs to `publishScore`. A flow can export a result with `returns`. It doesn’t automatically expose the error codes of its internal action. We call the action directly to name that error.

**Why repeat the `when` sentence?** The `reopen` step needs the IDs from `board`. If that call was skipped, there is no row to read. The compiler requires identical condition text on both steps. A step with this kind of condition, called a guard, also can’t supply the flow’s unconditional `returns`.

**Why check both pages?** A corrected detail page can coexist with a cached 2–1 in the list. The two exact results make that disagreement visible. The change from revision 41 to 43 also explains why showing the original 1–1 would be wrong.

**Checkpoint** — 2 features, 6 flows, 3 actions. Remove only the `when` line under `reopen`. Look for `conditional step board needs the same guard`. Put the line back.

## 9. Challenge the duplicate rule

Someone suggests a shortcut. “If we’ve already seen revision 43, just return duplicate.” Think of a message that would make that shortcut dangerous.

Keep the revision and clock fixed. Change the score and notice. A duplicate acknowledgement would tell the provider that Matchday had accepted something it never saved. Append the counterexample to **`my-matchday/main.yaml`**.

```yaml
      conflicting-score:
        as: feed
        story: Attempt to restore the goal without advancing the revision.
        when: EC match M17 is 1–1 at revision 43 after the correction.
        steps:
          - dispute:
              perform: publishScore
              inputs:
                competition: {value: EC}
                match: {value: M17}
                score: {value: {revision: 43, status: live, clock: 70′, home: 2, away: 1, notice: goal}}
              expect: {error: revision_conflict}
          - verify:
              as: fan
              use: show-score
              inputs: {competition: {value: EC}, match: {value: M17}}
              expect:
                result: {revision: 43, status: live, clock: 70′, home: 1, away: 1, notice: goal-ruled-out}
```

A failed step has no result. The fan can still look up M17 using the two IDs known before the failure. This read checks that the rejected update left the correction intact.

Each example establishes its own starting state with `when`. Flow order in the file doesn’t set up a database. The examples tell one story so you can follow them as a reader, and each case gives a tester enough information to run it independently.

**Checkpoint** — 2 features, 7 flows, 3 actions.

### Choose an outcome for each call

A call can have at most one `expect`. Choose the most precise claim you can support.

| What you want to pin down | What to write |
|---|---|
| The feed’s exact acknowledgement | `expect: {result: duplicate}` |
| An error exposed by the action | `expect: {error: revision_conflict}` |
| A rule that applies to the call | `expect: {check: current-score}` on `readScore` |
| Whether a call completes when you don’t know the exact reply | `expect: {success: true}` or `expect: {success: false}` |

Try selecting `live-only` on the `readScore` step in `show-score`. The check exists, but only the list query inherits it. A finished match must remain readable by ID. Restore `score-line` after the experiment.

## 10. Blow the final whistle

Marta saved a link to the match. At full time the fixture should disappear from Live, yet the link should still show the final score. This is a good way to catch an implementation that deletes the match when it leaves the list.

Write an eighth flow called `final-whistle` before looking at the answer.

1. Start with M17 as the only live fixture in EC. The last stored revision is 43.
2. The next report we receive is revision 60. It carries the complete 1–1 result, status `finished`, clock `FT` and a cleared notice.
3. Ask for the competition’s live list. Then open the saved link. Where will the match ID come from if the list is empty?

<details>
<summary>Compare your flow with one possible answer</summary>

Append this block to **`my-matchday/main.yaml`** if you haven’t already written the flow.

```yaml
      final-whistle:
        as: fan
        story: Return to the saved match link after it leaves the live list.
        when: M17 is the only live match in EC. The feed jumps from revision 43 to 60.
        steps:
          - finish:
              as: feed
              use: publish-score
              inputs:
                competition: {value: EC}
                match: {value: M17}
                score: {value: {revision: 60, status: finished, clock: FT, home: 1, away: 1, notice: null}}
              expect: {result: applied}
          - board:
              use: list-live
              inputs: {competition: {value: EC}}
              expect: {result: []}
          - saved-link:
              use: show-score
              inputs: {competition: {value: EC}, match: {value: M17}}
              expect:
                result: {revision: 60, status: finished, clock: FT, home: 1, away: 1, notice: null}
```

The missing revisions are safe to skip under our full-report rule. A feed that sent only changes such as “add one goal” would require a different recovery policy. `result: []` means the list request succeeded and found no live matches. The saved link supplies its own IDs. The explicit `notice: null` clears the earlier correction message.

</details>

**Checkpoint** — 2 features, 8 flows, 3 actions. You now have a complete product spec that you can review without choosing a user interface.

## 11. Connect the live list to the match page

A correct reply still allows a poor experience. The browser could announce the same goal twice, keep showing a stale score as live or bind a row to the wrong match. Give a tester a path through both screens.

**First**, append these context slots to **`my-matchday/model.yaml`**. Align `context` with `services`.

```yaml
context:
  selectedCompetition: {type: CompetitionId, supplied_by: The competition picker or saved URL.}
  selectedMatch: {type: MatchId, supplied_by: The selected row or saved URL.}
```

**Next**, create **`my-matchday/web.yaml`**.

```yaml
platform: web
flows:
  follow-match:
    title: Open the Lisbon match
    visits:
      - screen: board
      - screen: detail
        via: {kind: control, control: match-link}
    implements:
      open-from-board: {board: 1, open: 2}

screens:
  board:
    title: Live scores
    regions:
      - {id: fixtures, name: Matches in play, parent: viewport}
    controls:
      - {id: match-link, role: link, region: fixtures, label: Lisbon Athletic v Rotterdam Union}
    bindings:
      - action: listLive
        inputs: {competition: selectedCompetition}
    checks:
      - ref: fixtures
        given: The feed has corrected the score to 1–1 at 70 minutes.
        probe: Return to the live list after reconnecting.
        expect: One Lisbon row shows 1–1 and Goal ruled out.
  detail:
    title: Match centre
    regions:
      - {id: score-line, name: Score and match status, parent: viewport}
    controls: []
    bindings:
      - action: readScore
        inputs: {competition: selectedCompetition, match: selectedMatch}
    checks:
      - ref: score-line
        given: The page is open at 1–1 and the same Lisbon goal arrives twice.
        probe: Time the update from acceptance of the first delivery and count the announcements.
        expect: Show 2–1 within five seconds without a reload and announce the goal once.
      - ref: score-line
        given: The connection drops while the page shows 2–1.
        probe: Interrupt updates, then reconnect after the goal is ruled out.
        expect: Show Reconnecting with 2–1, then 1–1 with Goal ruled out.
```

**Finally**, append the following to **`my-matchday/main.yaml`**. Align `platforms` with `features` at the left edge.

```yaml
platforms:
  web: {file: web.yaml, view_format: html}
```

Walk through the mapping as Marta.

1. Visit **1** opens the board. A binding without a control runs a query on load. It supplies the competition from the picker.
2. Marta follows `match-link` on the board. The `via` entry names the control on the preceding screen. Visit **2** opens the detail page with the selected IDs.
3. `implements` connects the `board` and `open` steps of `open-from-board` to those visit numbers. The checks under each screen tell a tester where to look, what to do and what to expect.

A screen binding supplies **every** action input from a context slot of the same type. A story can leave an argument unspecified. A binding must tell the screen where to get it. Try changing `match: selectedMatch` to `match: selectedCompetition` and run the compiler. Then restore the binding.

The screen mapping describes the initial reads and the behavior Marta should observe. An implementation can poll or subscribe to a stream. Either choice has to meet the same five-second goal and survive the tunnel.

Check your work against the finished package.

```sh
cargo run --locked -- check my-matchday
cargo run --locked -- check tutorial/matchday
```

Both summaries should report **2 features, 8 flows and 3 actions**. The screens reuse the behavior you’ve already described.

## 12. Review the match with someone else

Give a teammate the [delivery table](#2-decide-what-a-score-must-tell-you) with the final two columns covered. You play the feed. They play the service. A third person can describe what Marta sees. At every delivery compare three answers independently.

- What acknowledgement or error does the provider receive?
- What revision and score can a fresh read return?
- What can Marta see with her current connection?

If someone predicts a different answer, find the smallest edit that settles the disagreement. Compare `goal-twice.retry` with `conflicting-score.dispute`. Both reuse a revision. Only one repeats all the fields. That difference decides whether the feed receives an acknowledgement or an error.

### Record what you actually know

The rules here use `basis: proposed` because we designed this service. As you learn more, keep the evidence beside the decision it supports.

| Evidence about Matchday | How to record it |
|---|---|
| The team chose a five-second target. | Keep `basis: proposed`. A `note` on the flow can explain why the clock starts at acceptance. |
| A tester reproduced the reconnect sequence on a build. | Use `basis: observed` for the behavior they saw. Record the build, starting state, deliveries and visible result. |
| The provider publishes a guarantee about revisions. | Use `basis: documented` for that guarantee. Add a [source](../FORMAT.md#checks) under `sources` in `model.yaml` with its title, URL and the check ID in `supports`. |
| A test exercises two conflicting reports with the same revision. | Add a [direct test link](../FORMAT.md#direct-source-links) on the relevant check, pinned to the commit and line range. Keep the source entry for any documented rule. |

If the team uses reconciliation, [`note` and `lock`](../FORMAT.md#human-notes-and-locks) can preserve decisions. Locking `recover-correction` protects that flow’s steps and checks. The `publishScore` action it calls still belongs to `publish-score` and can change independently.

### One last test

Imagine the page shows 1–1 at 70′ after the tunnel, with no explanation. The totals are right. Would you ship it?

Compare `recover-correction.reopen` with the inspection on the match page. The first asks the service to return `notice: goal-ruled-out`. The second asks the interface to show “Goal ruled out”. If the service returns the notice and the page drops it, you know where to investigate. That’s the answer Marta needed when she came out of the tunnel.
