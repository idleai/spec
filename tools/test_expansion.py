"""Regression tests for the example inventories and comparisons. Run from the repository root."""

from copy import deepcopy
import csv
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest

import yaml

from tools.compare import edits
from tools.expand import action_inputs, complete_inputs, interface_details
from tools.reconcile_examples import replay_seeds
from tools.reuse.factor import expand, factor


class Replay(unittest.TestCase):
    def test_migrate_pinned_inputs_without_changing_source(self):
        for prefix in ("spec", "idle-spec/0.1"):
            with self.subTest(prefix=prefix), TemporaryDirectory() as tmp:
                before, after = Path(tmp) / "before", Path(tmp) / "after"
                product = before / "redis"
                product.mkdir(parents=True)
                after.mkdir()
                entry = f"format: {prefix}/product\ncontracts:\n  read: {{kind: query}}\nfeatures: {{}}\n"
                (product / "main.yaml").write_text(entry)
                (product / "model.yaml").write_text("types: {}\n")
                migrated = replay_seeds(None, before, ["redis"], after) / "redis"
                self.assertEqual((product / "main.yaml").read_text(), entry)
                self.assertEqual((migrated / "main.yaml").read_text(),
                                 "format: idle-spec/0.1.1/product\nfeatures: {}\n")
                self.assertEqual((migrated / "model.yaml").read_text(),
                                 "action_templates:\n  read: {kind: query}\ntypes: {}\n")


class Comparison(unittest.TestCase):
    def test_tables_match_the_workspace_and_replay_cases(self):
        examples = Path(__file__).resolve().parents[1] / "examples"
        products = yaml.safe_load((examples / "open-source.yaml").read_text())["products"]

        def rows(name):
            with (examples / "comparison" / name).open() as stream:
                return list(csv.DictReader(stream))

        self.assertCountEqual(
            [(row["product"], row["version"]) for row in rows("counts.csv")],
            [(product, phase) for product in products for phase in ("before", "after", "expanded")],
        )
        cases = [(row["product"], row["flow"], row["edit"]) for row in rows("experiments.csv")]
        self.assertEqual({product for product, _, _ in cases}, set(products))
        self.assertCountEqual(cases, [case[:3] for case in edits()])


class Signatures(unittest.TestCase):
    def test_interface_checks_and_result_constraints_are_independent(self):
        types = {"Frame": {"x-signature": "DataFrame"},
                 "Number": {"x-signature": "int", "type": "integer"}, "Unknown": {}}
        spec = {
            "product": {"checks": {"public": "Product rule."}},
            "model": {"action_templates": {
                "shared": {"checks": {"common": "Template rule."}},
                "read": {"with": ["shared"], "result": "Frame"},
            }},
        }
        feature = {"checks": {"feature": "Feature rule."}}
        flow = {"checks": {"local": "Flow rule."}}
        action = {"extends": "read", "with": ["shared"], "checks": ["explicit"]}
        before = deepcopy(action)
        self.assertEqual(interface_details(spec, types, feature, flow, action),
                         ({"public", "feature", "explicit", "common"}, "signature-only"))
        self.assertEqual(action, before)
        self.assertEqual(interface_details(spec, types, feature, flow, {"result": "Number"}),
                         ({"public", "feature", "local"}, "schema"))
        self.assertEqual(interface_details(spec, types, feature, flow, {"result": "Unknown"})[1],
                         "unspecified")

    def test_repeated_parameters_are_shared_only_for_identical_types(self):
        actions = {}
        for i in range(10):
            actions[f"api.readResource{i}"] = {
                "kind": "query",
                "inputs": {
                    "namespace": "Namespace",
                    "pretty": {"type": "Flag", "required": i == 0},
                    "name": "Name" if i else "OtherName",
                },
                "result": f"Resource{i}",
                "errors": {"unauthorized": {"check": "denied", "type": "Problem"}},
            }
        before = deepcopy(actions)
        result = factor("kubernetes", actions, inherit=True, use_parts=True)
        self.assertTrue(result["action_templates"])
        self.assertEqual(before, actions)
        for key, signature in result["actions"].items():
            self.assertEqual(expand(result["action_templates"], signature), before[key])

    def test_completion_traverses_both_parents_of_an_action(self):
        call = {"perform": "apply", "inputs": {"name": {"input": "item"}, "limit": {"value": 0}}}
        spec = {
            "model": {"action_templates": {
                "identity": {"inputs": {"name": "Name"}},
                "write": {"extends": "identity", "inputs": {"namespace": "Namespace"}},
                "options": {"with": ["identity"], "inputs": {"dry": {"type": "Flag", "required": False}, "limit": "Count"}},
            }},
            "features": {"configuration": {"flows": {"save": {
                "inputs": {"item": "Name"}, "steps": [{"submit": call}],
                "actions": {"apply": {"extends": "write", "with": ["options"]}},
            }}}},
        }
        product = SimpleNamespace(spec=spec, types={}, model={"notes": {}})
        complete_inputs(product)
        self.assertEqual(call["inputs"]["name"], {"input": "item"})
        self.assertEqual(call["inputs"]["limit"], {"value": 0})
        self.assertEqual(call["inputs"]["dry"], {"input": "callerInputs", "path": "/submit/dry"})
        self.assertEqual(product.model["notes"]["callerSupplied"]["save"]["submit"], ["namespace", "dry"])
        with self.assertRaisesRegex(ValueError, "Conflicting types"):
            action_inputs(spec, {"extends": "write", "inputs": {"name": "Number"}})


if __name__ == "__main__":
    unittest.main()
