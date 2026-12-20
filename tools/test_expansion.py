"""Regression tests for typed interface generation. Run from the repository root."""

from copy import deepcopy
from types import SimpleNamespace
import unittest

from tools.expand import action_inputs, complete_inputs, interface_details
from tools.reuse.factor import expand, factor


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
