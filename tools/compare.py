"""Compare the five source-backed products with the compilers from the historical study."""

import argparse
import csv
import json
import subprocess
import tempfile
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[1]
REPORT = ROOT / "build" / "comparison"


def load(path):
    return yaml.load(path.read_text(), Loader=getattr(yaml, "CSafeLoader", yaml.SafeLoader))


def flows(doc):
    return {k: f for group in doc["features"].values() for k, f in group.get("flows", {}).items()}


def metrics(path, version):
    main, model = [load(path / name) for name in ["main.yaml", "model.yaml"]]
    cases = flows(main)
    by_id = {k: a for flow in cases.values() for k, a in flow.get("actions", {}).items()}
    actions = by_id.values()
    steps = [v for f in cases.values() for step in f.get("steps", []) for v in step.values()]
    calls = [s for s in steps if isinstance(s, dict) and ("perform" in s or "use" in s)]
    full = partial = omitted = no_arguments = 0
    for call in calls:
        callee = by_id[call["perform"]] if "perform" in call else cases[call["use"]]
        parameters = callee.get("inputs", {})
        missing = parameters.keys() - call.get("inputs", {}).keys()
        if missing and version == "expanded":
            raise ValueError(f"{path.name} omits {missing} on {call}")
        if not parameters:
            no_arguments += 1
        elif not missing:
            full += 1
        elif call.get("inputs"):
            partial += 1
        omitted += len(missing)
    caller = model.get("notes", {}).get("callerSupplied", {})
    arguments = [v for c in calls for v in c.get("inputs", {}).values()]
    changes = [c for a in actions for c in a.get("changes", [])]
    scopes = [main["product"], *main["features"].values(), *cases.values()]
    return {
        "product": path.name,
        "version": version,
        "features": len(main["features"]),
        "flows": len(cases),
        "actions": len(actions),
        "checks": sum(len(s.get("checks", {})) for s in scopes),
        "types": len(model["types"]),
        "sources": len(model.get("sources", {})),
        "steps": len(steps),
        "calls": len(calls),
        "compositions": sum("use" in c for c in calls),
        "flow_inputs": sum("inputs" in f for f in cases.values()),
        "exports": sum("returns" in f for f in cases.values()),
        "bound_calls": sum("inputs" in c for c in calls),
        "arguments": len(arguments),
        "omitted": omitted,
        "full": full,
        "partial": partial,
        "no_arguments": no_arguments,
        "caller_records": len(caller),
        "caller_arguments": sum(len(args) for steps in caller.values() for args in steps.values()),
        "step_values": sum("step" in a for a in arguments),
        "paths": sum("path" in a for a in arguments),
        "outcomes": sum("expect" in c for c in calls),
        **{
            k: sum(k in c.get("expect", {}) for c in calls)
            for k in ["result", "success", "check", "error"]
        },
        "changes": len(changes),
        "targets": sum("target" in c for c in changes),
        "compound": sum("keys" in c.get("target", {}) for c in changes),
        **{k: sum(k in c for c in changes) for k in ["set", "increment", "decrement", "add", "remove"]},
    }


def edits():
    for edit in [
        "control",
        "perform",
        "undefined",
        "invalid-state",
        "wrong-instruction",
        "opposite-state",
        "evidence",
        "invent",
        "per-call",
    ]:
        yield "redis", "acknowledge-entry", edit, "acknowledgeEntry", "producer", "acknowledged"
    for edit in ["control", "handoff", "self-use", "order"]:
        yield "docker-compose", "bring-up-stack", edit, None, "operator", None
    for product, flow, changes in [
        ("pandas", "parse-dates", ["control", "incompatible", "binding", "step-input"]),
        ("kubernetes", "delay-retry", ["control", "unsafe-delay"]),
        ("github-actions-runner", "run-build", ["control"]),
        ("github-actions-runner", "ephemeral-job", ["order"]),
    ]:
        for edit in changes:
            yield product, flow, edit, None, None, None


def mutate(doc, model, case):
    product, name, edit, key, role, check = case
    flow = flows(doc)[name]
    steps = flow["steps"]
    bodies = [next(iter(step.values())) for step in steps]
    if key:
        action = flow["actions"][key]
        change = action["changes"][0]
    match edit:
        case "control":
            pass
        case "perform":
            bodies[1]["as"] = role
        case "undefined":
            action["result"] = "AbsentType"
        case "invalid-state":
            change["to"] = "invalid"
        case "wrong-instruction":
            bodies[0]["use"] = name
        case "opposite-state":
            change["to"], change["from"] = change["from"], change["to"]
        case "evidence":
            model["sources"] = {k: s for k, s in model["sources"].items() if check not in s["supports"]}
        case "invent":
            flow["checks"][check]["expect"] = (
                "A duplicate attempt succeeds and applies the effect a second time."
            )
        case "per-call":
            bodies[0]["checks"] = [check]
        case "handoff":
            bodies[2]["as"] = role
        case "self-use":
            bodies[2]["use"] = name
        case "order" if product == "github-actions-runner":
            steps.reverse()
        case "order":
            steps[2], steps[3] = steps[3], steps[2]
        case "incompatible":
            flow["actions"]["parseOrderDates"]["result"] = "Flag"
        case "binding":
            flow["actions"]["parseOrderDates"]["inputs"]["orders"] = "Text"
        case "unsafe-delay":
            flow["checks"]["delay-retry"]["expect"] = (
                "Schedule the retry immediately after a counted failure, with zero delay."
            )
        case "step-input":
            bodies[0]["inputs"] = {"orders": "load"}
        case _:
            raise ValueError(edit)


def run(examples, compiler):
    results = {}
    with tempfile.TemporaryDirectory() as temp:
        for case in edits():
            product, flow, tag, *_ = case
            package = Path(temp) / product
            if not package.exists():
                subprocess.run([compiler, "check", examples / product], stdout=subprocess.DEVNULL, check=True)
                package.mkdir()
            # Read the original every time. No edit depends on an earlier mutation.
            docs = {k: load(examples / product / k) for k in ["main.yaml", "model.yaml"]}
            mutate(docs["main.yaml"], docs["model.yaml"], case)
            for name, doc in docs.items():
                # JSON is valid YAML and keeps the null/Boolean test values exact.
                (package / name).write_text(json.dumps(doc, ensure_ascii=False))
            checked = subprocess.run(
                [compiler, "check", package], capture_output=True, text=True, check=False
            )
            if checked.returncode not in (0, 1) or "panicked" in checked.stderr:
                raise RuntimeError(checked.stderr)
            if tag == "control" and checked.returncode:
                raise ValueError(checked.stderr)
            results[(product, flow, tag)] = "rejected" if checked.returncode else "accepted"
    return results


def report(name, rows):
    with (REPORT / name).open("w") as stream:
        writer = csv.DictWriter(stream, list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def compare(before, old, current, after=ROOT / "examples"):
    REPORT.mkdir(exist_ok=True, parents=True)
    original, unchanged, updated = run(before, old), run(before, current), run(after, current)
    rows = []
    stats = []
    for key, result in original.items():
        rows.append(
            {
                "product": key[0],
                "flow": key[1],
                "edit": key[2],
                "baseline": result,
                "new_compiler_old_specs": unchanged[key],
                "new_specs": updated[key],
            }
        )
    for name in sorted({product for product, _, _ in original}):
        stats.extend([metrics(before / name, "before"), metrics(after / name, "after")])
        detail = after.parent / "build/expanded" / name
        if detail.is_dir():
            subprocess.run([current, "check", detail], check=True, stdout=subprocess.DEVNULL)
            stats.append(metrics(detail, "expanded"))
    report("experiments.csv", rows)
    report("counts.csv", stats)
    for key in ("baseline", "new_compiler_old_specs", "new_specs"):
        print(key, sum(row[key] == "rejected" for row in rows), "rejected mutations")
    for row in rows:
        if row["baseline"] != row["new_specs"]:
            print(row["product"], row["flow"], row["edit"], row["baseline"], "to", row["new_specs"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path, help="Baseline examples directory")
    parser.add_argument("old", type=Path, help="Baseline spec binary")
    parser.add_argument("--after", type=Path, default=ROOT / "examples", help="Revised examples directory")
    parser.add_argument("--current", type=Path, default=ROOT / "target/debug/spec", help="Revised compiler")
    args = parser.parse_args()
    compare(args.before, args.old, args.current, args.after)
