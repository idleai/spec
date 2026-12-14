# Semantic operations in Rust

The authored hierarchy is **product → feature → flow**. The compiler derives relations from it in memory. No graph database, new YAML sections or generated IDs are required.

## What changes if a shared flow changes?

```sh
cargo run --locked -- impact examples/eventbrite/main.yaml retrieve-ticket
```

In [Eventbrite](../examples/eventbrite/main.md), `buy-ticket` calls `retrieve-ticket`. The organizer’s `run-admission` flow calls `buy-ticket`, so a change to ticket retrieval reaches both callers. The `admit-and-settle` feature also lists `retrieve-ticket` in `uses`.

```json
{
  "flow": "retrieve-ticket",
  "features": ["get-and-manage-tickets", "admit-and-settle"],
  "flows": ["buy-ticket", "retrieve-ticket", "run-admission"],
  "cases": ["from-publishing-to-admission", "separate-date-inventory"],
  "platforms": ["web", "ios"]
}
```

The [graph](../src/graph.rs) distinguishes membership from execution. A feature's `uses` adds a flow to that feature. A step's `use` adds a directed edge from caller to component. A step's `perform` calls an action. An action's owning flow alone does not establish a call.

1. Resolve IDs and check scope. Reject cycles before propagating case links.
2. Associate a case with a flow when it covers a check declared there or exercises an action in that flow's steps. Propagate those links from components to callers. Feature checks also link cases directly to their declaring feature.
3. For `impact`, walk edges backwards from the requested flow. Return that flow and all callers in declaration order, their feature memberships, related cases and platforms with explicit trace mappings. The result is a review list. One case might exercise only part of the affected behavior.

Applications can query the [library](../src/lib.rs) without shelling out.

```rust
use spec::Spec;
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let product = Spec::load(Path::new("examples/eventbrite/main.yaml"))?;
    let operations = product.reachable_actions("buy-ticket")?;
    assert_eq!(operations.into_iter().collect::<Vec<_>>(), ["issueOrder", "retrieveTicket"]);
    assert_eq!(product.impact("retrieve-ticket")?.features, ["get-and-manage-tickets", "admit-and-settle"]);
    Ok(())
}
```

## Which flows lack implementation evidence?

```sh
cargo run --locked --no-default-features --features rules -- review examples/ifttt/main.yaml examples/eventbrite/main.yaml
```

The [optional rules](../src/rules.rs) use Ascent to compute action reachability independently and compare it with the graph for every flow. A disagreement fails the command. A missing trace or case is a review finding. For example, the [Eventbrite cases](../examples/eventbrite/examples.yaml) exercise `scanTicket` twice with the same ticket. The review reports that neither platform binds that command to a screen.

| JSON field | Interpretation |
|---|---|
| `reachable_flow_action_pairs` | Distinct pairs of a flow and an action called directly or through any depth of composition. |
| `without_trace` | Flows with no explicit platform implementation. A component's trace belongs to that component. |
| `without_case` | Flows without a linked case under the propagation rules above. |
| `without_trace_or_case` | Flows in both preceding lists. |
| `flow_command_pairs_without_binding` | Each flow and reachable command for which no screen binds that command anywhere in the product. Background work may legitimately have no screen. |

Each line is one product. A binding on one platform suffices for this query. A trace can map only some steps. Missing evidence describes the supplied specification and cannot establish real-world behavior.

## Library decision

| Library | Decision | Where it helps |
|---|---|---|
| [cddl-cat](https://docs.rs/cddl-cat/latest/cddl_cat/ast/) | Use at build time | Parses the [product grammar](../schema/spec.cddl) for the [JSON Schema](../codegen/schema.rs) and [Swift-style](../codegen/swift.rs) generators. |
| [jsonschema](https://docs.rs/jsonschema/latest/jsonschema/) | Use in the compiler | Validates documents against the generated Draft 2020-12 schema and domain values against the product’s own schemas. Format checking is explicitly enabled. External file and network resolution features are disabled. |
| [petgraph](https://docs.rs/petgraph/latest/petgraph/algo/fn.toposort.html) | Use in the compiler | Topological order detects cycles and gives an order for propagation. [Depth-first search](https://docs.rs/petgraph/latest/petgraph/visit/struct.Dfs.html) handles dependency queries in either direction. |
| [Ascent](https://docs.rs/ascent/latest/ascent/macro.ascent.html) | Use for optional rules | Rust Datalog rules can express recursive reachability and combine it with the absence of evidence. The current experiment keeps rule definitions in source code. |
| [Salsa](https://docs.rs/salsa/latest/salsa/) | Revisit for an editor or watch mode | Its tracked computations can invalidate cached queries selectively when inputs change. A single CLI invocation has little opportunity to reuse those results. |
| [Oxigraph](https://docs.rs/oxigraph/latest/oxigraph/) | Revisit for a shared RDF catalog | SPARQL would support ad hoc joins across many products and external vocabularies. It would require an RDF mapping and stable identities across packages. |
| [Rudof](https://rudof-project.github.io/rudof/) | Revisit for graph interchange | SHACL and ShEx validation would help consumers of an RDF export. The current entry contract already has a JSON Schema. |

Keep deterministic reference checks in the compiler. Add a rule when a review question requires joining several kinds of evidence. For example, a future rule could find commands exercised by a case on a platform where that command lacks a screen binding. A reviewer would still need to distinguish background commands from missing UI work.
