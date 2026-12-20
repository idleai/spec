"""Find reusable action templates. Restrict candidates to recognizable product families."""

import json
import re
from collections import defaultdict
from copy import deepcopy

# These names suggest groups. Every parameter type must match the actual spec.
INPUTS = {
    "kubernetes": {
        "listOptions": "allowWatchBookmarks continue fieldSelector labelSelector limit pretty resourceVersion resourceVersionMatch sendInitialEvents shardSelector timeoutSeconds watch",
        "writeOptions": "dryRun fieldManager fieldValidation",
        "deleteOptions": "dryRun gracePeriodSeconds ignoreStoreReadErrorWithClusterBreakingPotential orphanDependents propagationPolicy",
        "objectPath": "name namespace pretty",
        "namedResource": "name pretty",
        "namespaceScope": "namespace pretty",
    },
    "docker-compose": {
        "invocation": "dry-run argv",
        "display": "format quiet",
        "recreation": "force-recreate no-recreate",
        "container": "index",
    },
    "github-actions-runner": {
        "workflowMessage": "context line command container",
        "fileCommand": "context filePath container",
        "execution": "executionContext",
        "callback": "context container",
    },
    "redis": {
        "byKey": "key",
        "keyAndValue": "key value",
        "keyAndField": "key field",
        "keyAndIndex": "key index",
        "interval": "start end",
        "cursor": "cursor pattern count",
    },
    "pandas": {
        "reducer": "axis skipna numeric_only",
        "axisOptions": "axis level",
        "callArguments": "args kwargs",
        "executionEngine": "engine engine_kwargs",
        "grouping": "by level as_index sort group_keys observed dropna",
        "aggregation": "skipna numeric_only",
        "numericColumns": "numeric_only",
    },
}


# Only combine actions in a recognizable family with identical field values.
def groups(slug, actions):
    bags = defaultdict(list)
    for key, action in actions.items():
        kind = action["kind"]
        args = action.get("inputs", {})
        if not key.startswith("api."):
            if len(action.get("allow", [])) == 1:
                bags[action["allow"][0] + "." + kind].append(key)
            continue
        op = key[4:]
        group = None
        if slug == "kubernetes":
            match = re.match(
                r"(list|watch|patch|replace|read|deleteCollection|delete|create)(?=[A-Z])",
                op,
            )
            if match:
                group = match[1] + "Resource"
        elif slug == "pandas" and "self" in args:
            receiver = args["self"]
            if isinstance(receiver, dict):
                receiver = receiver["type"]
            group = (
                receiver
                .removeprefix("Api.pandas.")
                .removeprefix("api.typing.")
                .rsplit(".", 1)[0]
            )
        elif slug == "docker-compose":
            group = "compose"
        elif slug == "redis" and "key" in args:
            group = "key"
        elif slug == "github-actions-runner":
            group = (
                "file"
                if op.startswith("file_")
                else "workflow"
                if "line" in args
                else "runnerApi"
            )
        if group:
            bags[group + "." + kind].append(key)
    return bags


def common(actions, ids):
    first = actions[ids[0]]
    fixed = {
        k: v
        for k, v in first.items()
        if k in ("kind", "allow", "service", "result")
        and all(actions[x].get(k) == v for x in ids)
    }
    args = {
        k: v
        for k, v in first.get("inputs", {}).items()
        if all(actions[x].get("inputs", {}).get(k) == v for x in ids)
    }
    if args:
        fixed["inputs"] = args
    return fixed


def parts(slug, actions):
    for name, fields in INPUTS[slug].items():
        keys = fields.split()
        matches = defaultdict(list)
        for key, action in actions.items():
            args = action.get("inputs", {})
            if key.startswith("api.") and all(k in args for k in keys):
                signature = json.dumps([args[k] for k in keys], sort_keys=True)
                matches[signature].append(key)
        if matches:
            # Use the modal exact signature. Leave every alternate type explicit.
            ids = max(matches.values(), key=len)
            inputs = actions[ids[0]]["inputs"]
            yield name, {"inputs": {k: inputs[k] for k in keys}}, ids
    if slug == "kubernetes":
        errors = defaultdict(list)
        for key, action in actions.items():
            if key.startswith("api.") and "unauthorized" in action.get("errors", {}):
                failure = action["errors"]["unauthorized"]
                check = failure["check"] if isinstance(failure, dict) else failure
                errors[check].append(key)
        for check, ids in errors.items():
            failure = actions[ids[0]]["errors"]["unauthorized"]
            if all(actions[key]["errors"]["unauthorized"] == failure for key in ids):
                yield check, {"errors": {"unauthorized": failure}}, ids


def cost(record, indent):
    # Approximate the price of a block before emitting it. Measure the final YAML separately.
    size = 0
    for key, value in record.items():
        size += indent + len(key) + 2
        if isinstance(value, dict):
            size += cost(value, indent + 2)
        elif isinstance(value, list):
            size += sum(indent + 3 + len(v) for v in value)
        else:
            size += 1 + len(str(value))
    return size


def factor(slug, actions, inherit, use_parts):
    active = deepcopy(actions)
    templates = {}

    def take(name, definition, targets, mode):
        if len(targets) < 3 or not definition:
            return
        changes = {}
        for key in targets:
            new = deepcopy(active[key])
            for field, value in definition.items():
                if field in ("inputs", "errors"):
                    for k, v in value.items():
                        if new[field].pop(k) != v:
                            raise ValueError(f"Signature mismatch at {key}.{field}.{k}")
                    if not new[field]:
                        del new[field]
                else:
                    if new.pop(field) != value:
                        raise ValueError(f"Signature mismatch at {key}.{field}")
            if mode == "extends":
                new = {"extends": name, **new}
            else:
                refs = new.pop("with", [])
                new = {"with": [*refs, name], **new}
                if "extends" in new:
                    new = {"extends": new.pop("extends"), **new}
            changes[key] = new
        price = cost({name: definition}, 2) + (0 if templates else len("action_templates:\n"))
        if sum(cost(active[k], 12) - cost(v, 12) for k, v in changes.items()) > price:
            if name in templates:
                raise ValueError(f"Duplicate action template {name}")
            templates[name] = definition
            active.update(changes)

    if inherit:
        for name, keys in groups(slug, actions).items():
            take(name, common(actions, keys), keys, "extends")
    if use_parts:
        for name, definition, targets in parts(slug, active):
            take(name, definition, targets, "with")
    edits = {k: v for k, v in active.items() if v != actions[k]}
    # Independent expansion is stricter than checking only the compiler indexes.
    for key, item in edits.items():
        if expand(templates, item) != actions[key]:
            raise ValueError(f"Action template changed {key}")
    return {"action_templates": templates, "actions": edits}


def expand(templates, item):
    refs = ([item["extends"]] if "extends" in item else []) + item.get("with", [])
    result = {}
    for record in [*(templates[k] for k in refs), item]:
        for field, value in record.items():
            if field in ("extends", "with"):
                continue
            if field in ("inputs", "errors"):
                target = result.setdefault(field, {})
                if target.keys() & value.keys():
                    raise ValueError(f"Overlapping {field} in generated templates")
                target.update(value)
            else:
                if field in result:
                    raise ValueError(f"Duplicate {field} in generated templates")
                result[field] = value
    return result
