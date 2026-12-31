import json
from http.server import ThreadingHTTPServer
from pathlib import Path
import subprocess
import threading
import unittest
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from dyno_studio import Handler


ROOT = Path(__file__).resolve().parents[1]


class DynoStudioApiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        subprocess.run(
            ["cargo", "build", "--bin", "dyno-box"],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        cls.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()
        cls.base_url = f"http://127.0.0.1:{cls.server.server_port}"

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()
        cls.thread.join()

    def request_json(self, path, body=None):
        data = None if body is None else json.dumps(body).encode("utf-8")
        request = Request(
            self.base_url + path,
            data=data,
            headers={"Content-Type": "application/json"} if data is not None else {},
        )
        try:
            with urlopen(request, timeout=10) as response:
                return response.status, json.loads(response.read())
        except HTTPError as error:
            try:
                return error.code, json.loads(error.read())
            finally:
                error.close()

    def test_health_and_info_are_available(self):
        status, health = self.request_json("/api/health")
        self.assertEqual(status, 200)
        self.assertEqual(health, {"status": "ok"})

        status, info = self.request_json("/api/phase01/info")
        self.assertEqual(status, 200)
        self.assertEqual(info["max_logical_addresses"], 100_000_000_000_000)
        self.assertEqual(info["max_valid_address"], 99_999_999_999_999)

    def test_address_and_reverse_conversion_use_rust_core(self):
        status, origin = self.request_json(
            "/api/phase01/address-to-coordinate", {"address": 0}
        )
        self.assertEqual(status, 200)
        self.assertEqual((origin["x"], origin["y"], origin["z"]), (0, 0, 0))

        status, reverse = self.request_json(
            "/api/phase01/coordinate-to-address",
            {"x": origin["x"], "y": origin["y"], "z": origin["z"]},
        )
        self.assertEqual(status, 200)
        self.assertEqual(reverse["address"], 0)

        status, maximum = self.request_json(
            "/api/phase01/address-to-coordinate", {"address": 99_999_999_999_999}
        )
        self.assertEqual(status, 200)
        status, round_trip = self.request_json(
            "/api/phase01/coordinate-to-address",
            {axis: maximum[axis] for axis in ("x", "y", "z")},
        )
        self.assertEqual(status, 200)
        self.assertEqual(round_trip["address"], 99_999_999_999_999)

    def test_invalid_values_are_reported_as_client_errors(self):
        status, response = self.request_json(
            "/api/phase01/address-to-coordinate", {"address": 100_000_000_000_000}
        )
        self.assertEqual(status, 400)
        self.assertIn("outside this universe", response["error"])

        status, response = self.request_json(
            "/api/phase01/coordinate-to-address", {"x": 46_416, "y": 0, "z": 0}
        )
        self.assertEqual(status, 400)
        self.assertIn("outside", response["error"])

        status, response = self.request_json(
            "/api/phase01/address-to-coordinate", {"address": True}
        )
        self.assertEqual(status, 400)
        self.assertIn("integer", response["error"])

    def test_validation_endpoint_returns_actual_rust_checks(self):
        status, report = self.request_json("/api/phase01/validate", {})
        self.assertEqual(status, 200)
        self.assertGreaterEqual(report["passed"], 6)
        self.assertEqual(report["failed"], 0)
        self.assertEqual(len(report["checks"]), report["passed"] + report["failed"])
        self.assertTrue(all(check["passed"] for check in report["checks"]))

    def test_chat_uses_rust_language_engine_and_bridge_session_facts(self):
        status, greeting = self.request_json("/api/chat", {"message": "नमस्ते"})
        self.assertEqual(status, 200)
        self.assertEqual(greeting["reply"], "नमस्ते! मैं आपकी क्या मदद कर सकता हूँ?")

        status, saved = self.request_json(
            "/api/chat",
            {
                "message": "remember: What is DYNO? = A numerical computing project."
            },
        )
        self.assertEqual(status, 200)
        self.assertIn("Saved", saved["reply"])
        status, fact = self.request_json("/api/chat", {"message": "what is dyno"})
        self.assertEqual(status, 200)
        self.assertEqual(fact["reply"], "A numerical computing project.")

    def test_request_size_is_bounded(self):
        status, response = self.request_json(
            "/api/phase01/validate", {"padding": "x" * 9_000}
        )
        self.assertEqual(status, 400)
        self.assertIn("bytes", response["error"])


if __name__ == "__main__":
    unittest.main()
