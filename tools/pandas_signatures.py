"""Inspect the pandas wheel built at the revision recorded in the product model."""

import functools
import hashlib
import importlib
import inspect
import json
import re
import sys
import tokenize
import warnings
from pathlib import Path

import pandas as pd


def resolve(name):
    parts = name.split(".")
    for length in range(len(parts), 0, -1):
        try:
            obj = importlib.import_module(".".join(parts[:length]))
        except ImportError:
            continue
        for token in parts[length:]:
            obj = getattr(obj, token)
        return obj


@functools.cache
def source_hash(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def describe(name):
    obj = resolve(name)
    prop = isinstance(obj, property)
    if prop:
        obj = obj.fget
    doc = inspect.getdoc(obj) or ""
    result = {"kind": "property" if prop else "call" if callable(obj) else "attribute"}
    result["summary"] = " ".join(doc.split("\n\n")[0].split())[:320]
    for line in doc.splitlines():
        if line.endswith(" : bool, default False") and line.startswith("inplace"):
            result["inplace"] = True
    returns = re.search(r"\n(?:Returns|Yields)\n-+\n([^\n]+)", doc)
    if returns:
        result["documentedReturn"] = returns[1].strip()
    try:
        raw = inspect.unwrap(obj)
        file = Path(inspect.getfile(raw))
        if file.suffix != ".py":
            raise ValueError(file)
        result["definition"] = str(file.relative_to(Path(pd.__file__).resolve().parent.parent))
        result["sourceHash"] = source_hash(file)
        result["line"] = inspect.getsourcelines(raw)[1]
    except (AttributeError, ValueError, TypeError, OSError, tokenize.TokenError):
        pass
    if not callable(obj):
        return result
    try:
        sig = inspect.signature(obj, eval_str=False)
    except (TypeError, ValueError):
        return result
    result["parameters"] = params = {}
    for key, parameter in sig.parameters.items():
        info = {"position": parameter.kind.name}
        if parameter.annotation is not inspect.Parameter.empty:
            info["annotation"] = inspect.formatannotation(parameter.annotation).strip("'")
        if parameter.default is not inspect.Parameter.empty:
            info["default"] = re.sub(" at 0x[0-9a-fA-F]+", "", repr(parameter.default))
        params[key] = info
    if sig.return_annotation is not inspect.Signature.empty:
        result["annotation"] = inspect.formatannotation(sig.return_annotation).strip("'")
    return result


if __name__ == "__main__":
    warnings.simplefilter("ignore")
    expected = sys.argv[1]
    actual = getattr(pd, "__git_version__", None)
    if actual not in (None, "None", "unknown", expected):
        raise SystemExit(f"Wrong pandas build {actual}, expected {expected}")
    result = {}
    for name in json.load(sys.stdin):
        try:
            result[name] = describe(name)
        except (AttributeError, ImportError, RuntimeError, TypeError, ValueError) as error:
            result[name] = {"kind": "unresolved", "reason": type(error).__name__}
    json.dump(result, sys.stdout)
