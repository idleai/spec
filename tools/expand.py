"""Expand the five behavior studies with their revision-pinned interface inventories."""

import argparse
import collections
import csv
import hashlib
import io
import json
import re
import shutil
import subprocess
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "build" / "expanded"
LOADER = getattr(yaml, "CSafeLoader", yaml.SafeLoader)
DUMPER = getattr(yaml, "CSafeDumper", yaml.SafeDumper)


def read(path):
    return yaml.load(path.read_text(), Loader=LOADER)


def identifier(raw):
    return re.sub("[^a-zA-Z0-9_.-]", "_", raw)


def ref(name):
    return {"$ref": "#/$defs/" + name}


def revision(path, *args):
    return subprocess.check_output(["git", "-C", path, *args], text=True).strip()


class Product:
    def __init__(self, slug, action_templates=False):
        self.slug = slug
        self.action_templates = action_templates
        self.generated = {}
        self.root = ROOT / "data" / "checkouts" / slug
        folder = ROOT / "examples" / slug
        self.spec, self.model = (read(folder / f"{name}.yaml") for name in ("main", "model"))
        self.model_source = self.spec["model"]
        self.spec["model"] = self.model
        self.types = self.model["types"]
        self.pin = self.model["notes"]["revision"]
        if revision(self.root, "rev-parse", "HEAD") != self.pin or revision(
            self.root, "status", "--porcelain"
        ):
            raise ValueError(f"Expected a clean {slug} checkout at {self.pin}")
        with (folder / "coverage.tsv").open() as stream:
            self.links = {
                r["surface"]: r["reviewed_checks"].split()
                for r in csv.DictReader(stream, delimiter="\t")
                if r["reviewed_checks"] not in ("", "-")
            }
        self.index = {}
        self.coverage = []
        self.model["notes"]["interfaces"] = self.index
        self.spec["product"]["roles"]["caller"] = "Invokes a published or internal interface."
        self.groups = collections.Counter()
        self.cache = {}
        self.checks = set(self.spec["product"].get("checks", {}))
        for template in self.model.get("action_templates", {}).values():
            self.checks.update(template.get("checks", {}))
        for feature in self.spec["features"].values():
            for scope in [feature, *feature.get("flows", {}).values()]:
                self.checks.update(scope.get("checks", {}))

    def schema(self, schema, label="Parameter"):
        if list(schema) == ["$ref"]:
            return schema["$ref"].removeprefix("#/$defs/")
        identity = json.dumps(schema, sort_keys=True)
        if identity not in self.cache:
            suffix = hashlib.sha256(identity.encode()).hexdigest()[:12]
            key = f"Api.{identifier(label)[:50]}.{suffix}"
            if key in self.types:
                raise ValueError(key)
            self.cache[identity] = key
            self.types[key] = schema
        return self.cache[identity]

    def add(self, group, name, story, inputs, result, kind, metadata, *, unauthorized=False):
        key = "api." + identifier(name)
        if name in self.index:
            raise ValueError(f"Duplicate {name}")
        self.groups[group] += 1
        self.index[name] = {"flow": key, "section": group, **metadata}
        if self.links.get(name):
            self.index[name]["reviewedChecks"] = self.links[name]
        self.coverage.append(
            [name, group, ",".join(inputs) or "-", " ".join(self.links.get(name, [])) or "-"]
        )
        if self.action_templates and self.slug == "docker-compose":
            # Compose already declares each command. Reuse the reviewed action
            # (and its checks) instead of generating a second signature.
            action = "cli." + name.removeprefix("docker ").replace(" ", ".")
            command = self.spec["features"]["command-line"]["flows"]["choose-command"]
            if set(action_inputs(self.spec, command["actions"][action])) != set(inputs):
                raise ValueError(f"Command inputs changed for {action}")
            self.index[name].update(flow="choose-command", action=action)
            return
        feature = self.spec["features"].setdefault(
            "interface." + identifier(group),
            {"goal": f"Use the {group} interfaces in {self.spec['product']['name']}.", "flows": {}},
        )
        if key in feature["flows"]:
            raise ValueError(f"Duplicate {key}")
        call = {"perform": key}
        flow = {"as": "caller", "story": story.strip() or name}
        action = {"kind": kind, "result": result}
        if inputs:
            flow["inputs"] = dict(inputs)
            action["inputs"] = dict(inputs)
            call["inputs"] = {arg: {"input": arg} for arg in inputs}
        flow.update(returns="invoke", steps=[{"invoke": call}], actions={key: action})
        self.generated[key] = action
        if unauthorized:
            check = "unauthorized." + identifier(group)
            feature["checks"] = {check: "The operation declares HTTP 401 for an unauthorized request."}
            action["errors"] = {"unauthorized": check}
            flow["steps"].append(
                {
                    "denied": {
                        "perform": key,
                        "when": "The request is unauthorized.",
                        "expect": {"error": "unauthorized"},
                    }
                }
            )
            if inputs:
                flow["steps"][-1]["denied"]["inputs"] = {arg: {"input": arg} for arg in inputs}
        feature["flows"][key] = flow

    def share_signatures(self):
        if __package__:
            from .reuse.factor import factor
        else:
            from reuse.factor import factor

        actions = self.generated
        if not actions:
            return
        edits = factor(self.slug, actions, inherit=True, use_parts=True)
        if edits["action_templates"]:
            templates = self.model.setdefault("action_templates", {})
            if templates.keys() & edits["action_templates"].keys():
                raise ValueError("Generated action template shadows an existing declaration")
            templates.update(edits["action_templates"])
        for name, signature in edits["actions"].items():
            actions[name].clear()
            actions[name].update(signature)

    def save(self, refresh):
        if self.links.keys() - self.index.keys():
            raise ValueError(self.links.keys() - self.index.keys())
        for checks in self.links.values():
            if set(checks) - self.checks:
                raise ValueError(set(checks) - self.checks)
        index = ROOT / "examples" / self.slug / "coverage.tsv"
        text = io.StringIO()
        writer = csv.writer(text, delimiter="\t", lineterminator="\n")
        writer.writerow(["surface", "group", "arguments", "reviewed_checks"])
        writer.writerows(sorted(self.coverage))
        if refresh:
            index.write_text(text.getvalue())
        elif text.getvalue() != index.read_text():
            raise ValueError(f"Stale inventory {index}. Review the inputs before using --refresh.")
        out = BUILD / self.slug
        out.mkdir(parents=True, exist_ok=True)
        main = {**self.spec, "model": self.model_source}
        for key, value in [("main", main), ("model", self.model)]:
            with (out / f"{key}.yaml").open("w") as stream:
                yaml.dump(value, stream, Dumper=DUMPER, sort_keys=False, allow_unicode=True, width=110)
        flows = {
            key: (feature, flow) for feature in self.spec["features"].values()
            for key, flow in feature.get("flows", {}).items()
        }
        attached = opaque = 0
        with (out / "interfaces.tsv").open("w") as stream:
            writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
            writer.writerow(["name", "group", "flow", "source", "reviewed_checks",
                             "action_id", "action_checks", "linked_checks_on_action", "result_schema"])
            for name, row in self.index.items():
                feature, flow = flows[row["flow"]]
                # Kubernetes metadata also has an "action" field for the HTTP operation.
                key = row["action"] if row["flow"] == "choose-command" else row["flow"]
                links = self.links.get(name, [])
                checks, result = interface_details(
                    self.spec, self.types, feature, flow, flow["actions"][key]
                )
                shared = sorted(checks.intersection(links))
                attached += bool(shared)
                opaque += result == "signature-only"
                writer.writerow([name, row["section"], row["flow"], row["file"], " ".join(links),
                                 key, " ".join(sorted(checks)), " ".join(shared), result])
        print(
            f"{self.slug}  {len(self.index)} entries in {len(self.groups)} groups. "
            f"{len(self.links)} linked to reviewed checks, {attached} with a linked check on the action. "
            f"{opaque} signature-only results.",
            flush=True,
        )


def parameter_schema(name):
    if isinstance(name, dict):
        name = name["type"]
    if name.endswith("[]"):
        return {"type": "array", "items": ref(name[:-2])}
    return ref(name)


def action_parts(spec, action):
    """Visit inherited declarations once, even when templates share a parent."""
    seen = set()
    templates = spec.get("model", {}).get("action_templates", {})

    def collect(item):
        parents = ([item["extends"]] if "extends" in item else []) + item.get("with", [])
        for parent in parents:
            if parent not in seen:
                seen.add(parent)
                yield from collect(templates[parent])
        yield item

    yield from collect(action)


def action_inputs(spec, action):
    fields = {}
    for item in action_parts(spec, action):
        for key, ty in item.get("inputs", {}).items():
            if fields.setdefault(key, ty) != ty:
                raise ValueError(f"Conflicting types for {key}")
    return fields


def interface_details(spec, types, feature, flow, action):
    """Keep related inventory links separate from checks applied by the compiler."""
    checks = set(spec["product"].get("checks", {}))
    checks.update(feature.get("checks", {}))
    if "checks" not in action:
        checks.update(flow.get("checks", {}))
    result = None
    for part in action_parts(spec, action):
        checks.update(part.get("checks", {}))
        result = part.get("result", result)
    schema = parameter_schema(result) if result.endswith("[]") else types[result]
    if isinstance(schema, dict) and schema.keys() == {"x-signature"}:
        return checks, "signature-only"
    if schema is True or isinstance(schema, dict) and schema.keys() <= {"description", "title"}:
        return checks, "unspecified"
    return checks, "schema"


def complete_inputs(product):
    """Stress the optional grammar by exposing each remaining argument to a caller.

    Each group is a schema of the values a scenario still has to supply. It is
    deliberately separate from step-to-step links established in the review.
    """
    flows = {
        k: f for group in product.spec["features"].values() for k, f in group.get("flows", {}).items()
    }
    actions = {k: a for flow in flows.values() for k, a in flow.get("actions", {}).items()}
    assumptions = {}
    done = set()

    def record(fields):
        return {
            "type": "object",
            "properties": fields,
            "required": list(fields),
            "additionalProperties": False,
        }

    def visit(name):
        if name in done:
            return
        done.add(name)
        flow = flows[name]
        gaps = {}
        for entry in flow.get("steps", []):
            step, call = next(iter(entry.items()))
            if not isinstance(call, dict):
                continue
            if "use" in call:
                visit(call["use"])
                parameters = flows[call["use"]].get("inputs", {})
            elif "perform" in call:
                parameters = action_inputs(product.spec, actions[call["perform"]])
            else:
                continue
            missing = {}
            for arg, typename in parameters.items():
                if arg in call.get("inputs", {}):
                    continue
                missing[arg] = parameter_schema(typename)
                call.setdefault("inputs", {})[arg] = {"input": "callerInputs", "path": f"/{step}/{arg}"}
            if missing:
                gaps[step] = record(missing)
        if gaps:
            typename = "Caller." + name
            if typename in product.types or "callerInputs" in flow.get("inputs", {}):
                raise ValueError(f"Reserved expansion name in {name}")
            flow.setdefault("inputs", {})["callerInputs"] = typename
            product.types[typename] = record(gaps)
            assumptions[name] = {step: list(schema["properties"]) for step, schema in gaps.items()}

    for name in flows:
        visit(name)
    product.model["notes"]["callerSupplied"] = assumptions


def compose(p, _):
    scalar = {
        "bool": "boolean",
        "int": "integer",
        "string": "string",
        "filter": "string",
        "bytes": "string",
    }
    listing = {"type": "array", "items": {"type": "string"}}
    exit_code = p.schema({"type": "integer", "description": "CLI exit code"}, "Exit")
    for file in sorted((p.root / "docs/reference").glob("docker_compose*.yaml")):
        cmd = read(file)
        name = cmd["command"].removeprefix("docker compose ")
        params = {}
        meta = {"file": str(file.relative_to(p.root))}
        for key in ["usage", "aliases", "deprecated", "hidden", "experimental", "cname", "pname"]:
            if key in cmd:
                meta[key] = cmd[key]
        for family in ["inherited_options", "options"]:
            meta[family] = []
            for opt in cmd.get(family, []):
                value = opt["value_type"]
                schema = listing if value in ("stringArray", "list") else {"type": scalar[value]}
                meta[family].append(dict(opt))
                if not opt.get("hidden"):
                    params[identifier(opt["option"])] = p.schema(schema, value)
        if cmd.get("usage", "").split("[OPTIONS]")[-1].strip():
            params["argv"] = p.schema(listing, "Arguments")
        query = name in {
            "docker compose",
            "alpha",
            "bridge",
            "bridge transformations",
            "bridge transformations list",
            "events",
            "images",
            "logs",
            "ls",
            "port",
            "ps",
            "stats",
            "top",
            "version",
            "volumes",
            "wait",
            "alpha viz",
        }
        p.add(
            cmd.get("pname") or "root",
            name,
            cmd["short"],
            params,
            exit_code,
            "query" if query else "command",
            meta,
        )


def reply_2020(value, root):
    if isinstance(value, list):
        return [reply_2020(v, root) for v in value]
    if not isinstance(value, dict):
        return value
    out = {k: reply_2020(v, root) for k, v in value.items()}
    # COMMAND DOCS recursively describes subcommands. Its document
    # root moves when embedding the standalone reply under product $defs.
    if out.get("$ref") == "#":
        out.update(ref(root))
    if isinstance(out.get("items"), list):
        out["prefixItems"] = out.pop("items")
        if "additionalItems" in out:
            out["items"] = out.pop("additionalItems")
    return out


def redis_properties(args):
    properties, required = {}, []
    for arg in args:
        name = arg["name"]
        if name in properties:
            raise ValueError(f"Repeated Redis parameter {name}")
        properties[name] = redis_operand(arg)
        if not arg.get("optional"):
            required.append(name)
    return {
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": False,
    }


def redis_operand(arg):
    kind = arg["type"]
    if kind == "oneof":
        schema = {"oneOf": [redis_properties([branch]) for branch in arg["arguments"]]}
    elif kind == "block":
        schema = redis_properties(arg["arguments"])
    elif kind == "pure-token":
        schema = {"const": arg.get("token", arg["name"])}
    else:
        value = {"integer": "integer", "unix-time": "integer", "double": "number"}.get(kind, "string")
        schema = {"type": value, "x-redis": kind}
    if arg.get("multiple"):
        return {"type": "array", "items": schema, "minItems": 1}
    return schema


def redis(p, _):
    for file in sorted((p.root / "src/commands").glob("*.json")):
        for key, cmd in json.loads(file.read_text()).items():
            name = (cmd.get("container", "") + " " + key).strip().upper()
            args = cmd.get("arguments", [])
            inputs = {
                identifier(k): p.schema(v, k) for k, v in redis_properties(args)["properties"].items()
            }
            result = "Api.Redis." + identifier(name)
            reply = cmd.get("reply_schema", {"description": "No upstream reply schema"})
            p.types[result] = reply_2020(reply, result)
            meta = {k: v for k, v in cmd.items() if k not in ("reply_schema", "summary")}
            meta.update(file=str(file.relative_to(p.root)), hasReplySchema="reply_schema" in cmd)
            flags = cmd.get("command_flags", [])
            query = "READONLY" in flags and "WRITE" not in flags and name not in {"XREADGROUP"}
            p.add(
                cmd["group"], name, cmd["summary"], inputs, result, "query" if query else "command", meta
            )


def kubernetes(p, _):
    file = "api/openapi-spec/swagger.json"
    api = json.loads((p.root / file).read_text().replace("#/definitions/", "#/$defs/"))
    p.types.update(api["definitions"])
    for path, methods in api["paths"].items():
        for verb, op in methods.items():
            if not isinstance(op, dict) or "operationId" not in op:
                continue
            inputs, params = {}, {}
            for item in methods.get("parameters", []) + op.get("parameters", []):
                if "$ref" in item:
                    item = api["parameters"][item["$ref"].split("/")[-1]]
                arg = identifier(item["name"])
                params[arg] = item
                schema = item.get("schema") or {
                    k: item[k]
                    for k in ["type", "items", "enum", "format", "minimum", "maximum"]
                    if k in item
                }
                inputs[arg] = p.schema(schema, arg)
            replies = [
                v.get("schema", {}) for status, v in op["responses"].items() if status.startswith("2")
            ]
            result = replies[0] if replies else {}
            if any(x != result for x in replies):
                result = {"anyOf": replies}
            gvk = op.get("x-kubernetes-group-version-kind", {})
            group = gvk.get("group") or ("core" if gvk else "discovery")
            meta = {
                "file": file,
                "path": path,
                "method": verb,
                "gvk": gvk,
                "parameters": params,
                "responses": op["responses"],
                "action": op.get("x-kubernetes-action"),
                "consumes": op.get("consumes", []),
                "produces": op.get("produces", []),
            }
            query = verb == "get" and meta["action"] != "connect"
            p.add(
                group,
                op["operationId"],
                f"{verb.upper()} {path} — {op.get('description', '')}",
                inputs,
                p.schema(result, "Response"),
                "query" if query else "command",
                meta,
                unauthorized="401" in op["responses"],
            )


def language_type(p, name):
    # A language type can carry much more information than a JSON primitive.
    # Retain the complete spelling, including unions and generics.
    schema = {"x-signature": name}
    scalar = {
        "bool": "boolean",
        "str": "string",
        "string": "string",
        "int": "integer",
        "float": "number",
        "double": "number",
        "void": "null",
        "None": "null",
    }
    if name in scalar:
        schema["type"] = scalar[name]
    return p.schema(schema, name)


def pandas(p, options):
    symbols = {}
    for file in sorted((p.root / "doc/source/reference").glob("*.rst")):
        module, collect = "pandas", False
        for line, text in enumerate(file.read_text().splitlines(), 1):
            if text.startswith(".. currentmodule::"):
                module = text.split("::")[-1].strip()
            if text.startswith(".. autosummary::"):
                collect = True
                continue
            if text and not text.startswith(" "):
                collect = False
            if collect and re.fullmatch(r" +~?[A-Za-z_][.a-zA-Z0-9_]*", text):
                name = text.strip().lstrip("~")
                if not name.startswith("pandas."):
                    name = module + "." + name
                symbols.setdefault(
                    name,
                    {"file": str(file.relative_to(p.root)), "referenceLine": line, "group": file.stem},
                )
    inspect = Path(__file__).with_name("pandas_signatures.py")
    details = json.loads(
        subprocess.check_output(
            [options.pandas_python, inspect, p.pin], input=json.dumps(list(symbols)), text=True
        )
    )
    checked_files = set()
    for name, meta in symbols.items():
        meta.update(details[name])
        if meta["kind"] == "unresolved":
            raise ValueError(f"Cannot resolve {name} in the pinned build. Check optional dependencies.")
        if "definition" in meta:
            src = p.root / meta["definition"]
            if src not in checked_files:
                if meta["sourceHash"] != hashlib.sha256(src.read_bytes()).hexdigest():
                    raise ValueError(f"The pandas build differs from {src}")
                checked_files.add(src)
            del meta["sourceHash"]
            if "line" in meta and meta["line"] > len(
                (p.root / meta["definition"]).read_text().splitlines()
            ):
                raise ValueError(f"Stale source location for {name}")
        owner, member = name.rsplit(".", 1)
        inputs = {}
        for key, info in meta.get("parameters", {}).items():
            hint = owner if key in ("self", "cls") else "Any"
            inputs[key] = language_type(p, info.get("annotation", hint))
        result = meta.get("annotation") or meta.get("documentedReturn") or "Any"
        changes = (
            meta.get("inplace")
            or "inplace" in inputs
            or member
            in {"insert", "update", "pop", "set_option", "reset_option", "to_clipboard", "plot"}
            or (
                member.startswith("to_")
                and inputs.keys()
                & {"path", "buf", "path_or_buf", "con", "excel_writer", "fname", "path_or_buffer"}
            )
        )
        story = meta.pop("summary")
        p.add(
            meta.pop("group"),
            name,
            name + (" — " + story if story else ""),
            inputs,
            language_type(p, result),
            "command" if changes else "query",
            meta,
        )


def runner(p, _):
    source = "src/Runner.Common/Constants.cs"
    constants = (p.root / source).read_text()
    settings = "src/Runner.Listener/CommandSettings.cs"
    valid = (p.root / settings).read_text().split("validOptions = new()")[1].split("};")[0]
    for group, body in re.findall(r"Commands\.(\w+)\] =\s*new string\[\]\s*\{([^}]*)\}", valid):
        name = re.search(rf'readonly string {group} = "([^"]+)"', constants)[1]
        inputs = {}
        for kind, key in re.findall(r"CommandLine\.(Args|Flags)\.(\w+)", body):
            section = constants.split("class " + kind)[1].split("}")[0]
            option = re.search(rf'string {key} = "([^"]+)"', section)[1]
            inputs[option] = language_type(p, "bool" if kind == "Flags" else "string")
        p.add(
            "listener",
            "listener/" + name,
            f"Process the {name} listener options.",
            inputs,
            language_type(p, "int"),
            "command",
            {"file": settings, "constants": source},
        )
    for group, file, token in [
        ("file", "FileCommandManager", "ContextName"),
        ("command", "ActionCommandManager", "Command"),
    ]:
        source = f"src/Runner.Worker/{file}.cs"
        body = (p.root / source).read_text()
        for match in re.finditer(rf'string {token} => "([^"]+)"', body):
            name = match[1]
            handler = re.findall(r"public sealed class (\w+)", body[: match.start()])[-1]
            fields = (
                {"context": "IExecutionContext", "filePath": "string", "container": "ContainerInfo"}
                if group == "file"
                else {
                    "context": "IExecutionContext",
                    "line": "string",
                    "command": "ActionCommand",
                    "container": "ContainerInfo",
                }
            )
            inputs = {k: language_type(p, value) for k, value in fields.items()}
            p.add(
                group,
                f"{group}/{name}",
                f"Route {name} to {handler}.",
                inputs,
                language_type(p, "void"),
                "command",
                {"file": source, "handler": handler, "line": body.count("\n", 0, match.start()) + 1},
            )
    artifacts = ROOT / "build/runner-interfaces"
    subprocess.run(
        ["dotnet", "build", ROOT / "tools/runner-interfaces", "--artifacts-path", artifacts, "-v:q"],
        check=True,
    )
    dll = artifacts / "bin/Interfaces/debug/Interfaces.dll"
    files = revision(p.root, "ls-files", "src/Runner.Listener", "src/Runner.Worker").splitlines()
    methods = json.loads(
        subprocess.check_output(["dotnet", dll, *[f for f in files if f.endswith(".cs")]], cwd=p.root)
    )
    overloads = collections.Counter()
    for method in methods:
        group = method["file"].split("/")[1]
        key = f"{group}.{method['owner']}.{method['name']}"
        overloads[key] += 1
        suffix = f".{overloads[key]}" if overloads[key] > 1 else ""
        inputs = {item["name"]: language_type(p, item["type"]) for item in method["parameters"]}
        kind = "query" if method["name"].startswith(("Get", "Is", "Has", "Read", "Find")) else "command"
        p.add(
            group,
            key + suffix,
            f"Call {key} and return {method['result']}.",
            inputs,
            language_type(p, method["result"]),
            kind,
            method,
        )


PROJECTS = {
    "docker-compose": compose,
    "redis": redis,
    "pandas": pandas,
    "kubernetes": kubernetes,
    "github-actions-runner": runner,
}

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=BUILD, help="Output directory for expanded products")
    parser.add_argument("--action-templates", action="store_true", help="Share matching interface signatures")
    parser.add_argument("--refresh", action="store_true", help="Rewrite the tracked argument indexes")
    parser.add_argument(
        "--pandas-python",
        default="python3",
        help="Python with the pinned pandas wheel and Jinja2 installed",
    )
    parser.add_argument("products", nargs="*", metavar="PROJECT")
    args = parser.parse_args()
    BUILD = args.out
    if BUILD.resolve().is_relative_to((ROOT / "examples").resolve()):
        parser.error("Keep expanded products separate from reviewed examples")
    products = args.products or list(PROJECTS)
    for slug in products:
        product = Product(slug, args.action_templates)
        complete_inputs(product)
        PROJECTS[slug](product, args)
        if args.action_templates:
            product.share_signatures()
        product.save(args.refresh)
    if args.action_templates and set(products) == set(PROJECTS):
        shutil.copyfile(ROOT / "examples/open-source.yaml", BUILD / "workspace.yaml")
