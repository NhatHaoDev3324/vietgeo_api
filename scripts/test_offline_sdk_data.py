import importlib.util
import json
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]
GENERATOR = ROOT / "scripts" / "build-offline-sdk-data.py"


class OfflineSdkDataTests(unittest.TestCase):
    def test_generated_catalogs_and_conversion_edges_match_migrations(self):
        spec = importlib.util.spec_from_file_location("offline_data", GENERATOR)
        self.assertIsNotNone(spec)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)

        data = module.build_data(ROOT)
        v1 = {unit["code"]: unit for unit in data["v1"]}
        v2 = {unit["code"]: unit for unit in data["v2"]}

        self.assertEqual(len(v1), 10794)
        self.assertEqual(len(v2), 3355)
        self.assertEqual(v1["01"]["name"], "Hà Nội")
        self.assertEqual(v1["01"]["name_en"], "Ha Noi")
        self.assertEqual(v1["01"]["full_name_en"], "Ha Noi City")
        self.assertEqual(v1["01"]["slug_en"], "ha-noi")
        self.assertEqual(v2["01"]["type_en"], "Centrally Governed City")
        self.assertIn("00016", v1)
        forward, reverse = data["conversions"]
        self.assertEqual(forward["00016"], {"status": "mapped", "targets": ["00004", "00008"]})
        self.assertIn("00016", reverse["00004"]["targets"])
        self.assertEqual(reverse["14698"]["status"], "incomplete")
        self.assertEqual(sum(len(row["targets"]) for row in forward.values()), 10632)
        self.assertEqual(sum(len(row["targets"]) for row in reverse.values()), 10632)

    def test_both_packages_contain_the_same_generated_data(self):
        spec = importlib.util.spec_from_file_location("offline_data", GENERATOR)
        self.assertIsNotNone(spec)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        expected = module.build_data(ROOT)
        source = (ROOT / "sdk" / "js" / "src" / "data.ts").read_text(encoding="utf-8")
        for name in ("v1", "v2", "conversions"):
            rust_data = json.loads((ROOT / "sdk" / "rust" / "src" / "data" / f"{name}.json").read_text(encoding="utf-8"))
            match = re.search(rf"export const {name}Json: string = (.+);", source)
            self.assertIsNotNone(match, name)
            js_data = json.loads(json.loads(match.group(1)))
            self.assertEqual(js_data, rust_data)
            self.assertEqual(expected[name], rust_data)


if __name__ == "__main__":
    unittest.main()
