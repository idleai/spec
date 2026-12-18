"""Regression tests for typed interface generation. Run from the repository root."""

from copy import deepcopy
from types import SimpleNamespace
import unittest

from tools.expand import action_inputs, complete_inputs
from tools.reuse.factor import expand, factor


class Signatures(unittest.TestCase):
    def test_repeated_parameters_are_shared_only_for_identical_types(self):
        actions = {}
        for i in range(10):
            actions[f"api.readResource{i}"] = {
                "kind": "query",
                "inputs": {
                    "namespace": "Namespace",
                    "pretty": "Flag",
                    "name": "Name" if i else "OtherName",
                },
                "result": f"Resource{i}",
                "errors": {"unauthorized": "denied"},
            }
        before = deepcopy(actions)
        result = factor("kubernetes", actions, inherit=True, use_parts=True)
        self.assertTrue(result["contracts"])
        self.assertEqual(before, actions)
        for key, signature in result["actions"].items():
            self.assertEqual(expand(result["contracts"], signature), before[key])

    def test_completion_traverses_both_parents_of_an_action(self):
        call = {"perform": "apply", "inputs": {"name": {"input": "item"}}}
        spec = {
            "contracts": {
                "identity": {"inputs": {"name": "Name"}},
                "write": {"extends": "identity", "inputs": {"namespace": "Namespace"}},
                "options": {"with": ["identity"], "inputs": {"dry": "Flag"}},
            },
            "features": {"configuration": {"flows": {"save": {
                "inputs": {"item": "Name"}, "steps": [{"submit": call}],
                "actions": {"apply": {"extends": "write", "with": ["options"]}},
            }}}},
        }
        product = SimpleNamespace(spec=spec, types={}, model={"notes": {}})
        complete_inputs(product)
        self.assertEqual(call["inputs"]["name"], {"input": "item"})
        self.assertEqual(call["inputs"]["dry"], {"input": "callerInputs", "path": "/submit/dry"})
        self.assertEqual(product.model["notes"]["callerSupplied"]["save"]["submit"], ["namespace", "dry"])
        with self.assertRaisesRegex(ValueError, "Conflicting types"):
            action_inputs(spec, {"extends": "write", "inputs": {"name": "Number"}})


if __name__ == "__main__":
    unittest.main()
