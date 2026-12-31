#!/usr/bin/env python3
"""Local DYNO Studio bridge for the Rust engine and procedural media routes."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json
import re
import subprocess
import threading
import uuid
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "studio_output"
OUT.mkdir(exist_ok=True)
HTML = ROOT / "studio.html"
MAX_REQUEST_BYTES = 8 * 1024
MAX_U64 = (1 << 64) - 1
MAX_U32 = (1 << 32) - 1
MAX_CHAT_MESSAGE_BYTES = 4096
MAX_CHAT_FACTS = 128
MAX_FACT_QUESTION_BYTES = 256
MAX_FACT_ANSWER_BYTES = 4096
FILE_NAME = re.compile(r"[a-f0-9]{32}\.(?:bmp|gif)\Z")
FACTS = {}
FACTS_LOCK = threading.Lock()


class BadRequest(ValueError):
    """A request cannot be represented by the Rust API."""


class EngineError(RuntimeError):
    """The Rust executable failed to return a valid result."""


def run_engine(*args, release=False):
    debug_binary = ROOT / "target" / "debug" / "dyno-box"
    release_binary = ROOT / "target" / "release" / "dyno-box"
    binary = release_binary if release and release_binary.is_file() else debug_binary
    if binary.is_file():
        command = [str(binary), *args]
    elif args[0] in ("image", "video"):
        command = ["cargo", "run", "--quiet", "--release", "--", *args]
    else:
        command = ["cargo", "run", "--quiet", "--bin", "dyno-box", "--", *args]

    try:
        result = subprocess.run(
            command,
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=240 if args[0] in ("image", "video") else 30,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise EngineError(f"Rust engine could not complete the request: {exc}") from exc

    if result.returncode:
        message = (result.stderr or result.stdout).strip()
        if result.returncode == 2:
            raise BadRequest(message or "Rust engine rejected the input.")
        raise EngineError(message or f"Rust engine exited with status {result.returncode}.")
    return result.stdout


def run_json_engine(*args):
    output = run_engine(*args)
    try:
        return json.loads(output)
    except json.JSONDecodeError as exc:
        raise EngineError("Rust engine returned an invalid JSON response.") from exc


def json_integer(data, key, maximum):
    value = data.get(key)
    if type(value) is not int or value < 0 or value > maximum:
        raise BadRequest(f"`{key}` must be an integer from 0 through {maximum}.")
    return value


class Handler(BaseHTTPRequestHandler):
    def send_json(self, status, data):
        raw = json.dumps(data, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        self.wfile.write(raw)

    def read_json(self):
        if self.headers.get_content_type() != "application/json":
            raise BadRequest("Content-Type must be application/json.")
        try:
            length = int(self.headers.get("Content-Length", ""))
        except ValueError as exc:
            raise BadRequest("A valid Content-Length header is required.") from exc
        if length <= 0 or length > MAX_REQUEST_BYTES:
            raise BadRequest(f"Request body must be between 1 and {MAX_REQUEST_BYTES} bytes.")
        try:
            payload = self.rfile.read(length).decode("utf-8")
            data = json.loads(payload)
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise BadRequest("Request body must contain valid UTF-8 JSON.") from exc
        if not isinstance(data, dict):
            raise BadRequest("Request JSON must be an object.")
        return data

    def do_GET(self):
        path = urlsplit(self.path).path
        if path.startswith("/files/"):
            name = path[len("/files/") :]
            if not FILE_NAME.fullmatch(name):
                self.send_json(404, {"error": "File not found."})
                return
            output_file = OUT / name
            if not output_file.is_file():
                self.send_json(404, {"error": "File not found."})
                return
            raw = output_file.read_bytes()
            self.send_response(200)
            self.send_header(
                "Content-Type", "image/bmp" if name.endswith(".bmp") else "image/gif"
            )
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("X-Content-Type-Options", "nosniff")
            self.end_headers()
            self.wfile.write(raw)
            return
        if path in ("/", "/studio.html"):
            raw = HTML.read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)
            return
        if path == "/api/health":
            self.send_json(200, {"status": "ok"})
            return
        if path == "/api/phase01/info":
            self.handle_engine_get("info")
            return
        self.send_json(404, {"error": "Unknown endpoint."})

    def handle_engine_get(self, *args):
        try:
            self.send_json(200, run_json_engine(*args))
        except BadRequest as exc:
            self.send_json(400, {"error": str(exc)})
        except EngineError as exc:
            self.send_json(502, {"error": str(exc)})

    def do_POST(self):
        path = urlsplit(self.path).path
        try:
            data = self.read_json()
            if path == "/api/phase01/address-to-coordinate":
                address = json_integer(data, "address", MAX_U64)
                response = run_json_engine("address-to-coordinate", str(address))
            elif path == "/api/phase01/coordinate-to-address":
                coordinate = tuple(
                    json_integer(data, axis, MAX_U32) for axis in ("x", "y", "z")
                )
                response = run_json_engine(
                    "coordinate-to-address", *(str(value) for value in coordinate)
                )
            elif path == "/api/phase01/validate":
                response = run_json_engine("validate")
            elif path == "/api/chat":
                response = self.handle_chat(data)
            elif path in ("/api/image", "/api/video"):
                response = self.handle_media(path, data)
            else:
                self.send_json(404, {"error": "Unknown endpoint."})
                return
            self.send_json(200, response)
        except BadRequest as exc:
            self.send_json(400, {"error": str(exc)})
        except EngineError as exc:
            self.send_json(502, {"error": str(exc)})

    def handle_chat(self, data):
        message = data.get("message")
        if not isinstance(message, str) or not message.strip():
            raise BadRequest("Message must be a non-empty string.")
        message = message.strip()
        if len(message.encode("utf-8")) > MAX_CHAT_MESSAGE_BYTES:
            raise BadRequest(
                f"Message must contain at most {MAX_CHAT_MESSAGE_BYTES} UTF-8 bytes."
            )

        match = re.fullmatch(r"remember:\s*(.*?)\s*=\s*(.+)", message, re.IGNORECASE)
        if match:
            question, answer = match.group(1).strip(), match.group(2).strip()
            if (
                not question
                or not answer
                or len(question.encode("utf-8")) > MAX_FACT_QUESTION_BYTES
                or len(answer.encode("utf-8")) > MAX_FACT_ANSWER_BYTES
            ):
                raise BadRequest("Saved fact exceeds its question or answer size limit.")
            with FACTS_LOCK:
                if question not in FACTS and len(FACTS) >= MAX_CHAT_FACTS:
                    raise BadRequest(f"DYNO session memory is limited to {MAX_CHAT_FACTS} facts.")
                FACTS[question] = answer
            return {"reply": "Saved in DYNO session memory: " + question}

        with FACTS_LOCK:
            facts = tuple(FACTS.items())
        args = ["chat", message]
        for question, answer in facts:
            args.extend(("--fact", question, answer))
        return {"reply": run_engine(*args).strip()}

    def handle_media(self, path, data):
        prompt = data.get("prompt")
        if not isinstance(prompt, str) or not prompt.strip() or len(prompt) > 300:
            raise BadRequest("Prompt must be a string of 1–300 characters.")
        kind = path.rsplit("/", 1)[-1]
        name = uuid.uuid4().hex + (".bmp" if kind == "image" else ".gif")
        destination = OUT / name
        try:
            settings = data.get("size", "512,512" if kind == "image" else "256,256,24,12")
            if not isinstance(settings, str):
                raise ValueError
            values = [int(value) for value in settings.split(",")]
            expected = 2 if kind == "image" else 4
            if len(values) != expected:
                raise ValueError
        except ValueError as exc:
            raise BadRequest("Output settings have an invalid format.") from exc

        if kind == "image":
            width, height = values
            args = ("image", str(destination), str(width), str(height), prompt.strip())
        else:
            width, height, frames, fps = values
            args = (
                "video",
                str(destination),
                str(width),
                str(height),
                str(frames),
                str(fps),
                prompt.strip(),
            )
        message = run_engine(*args, release=True)
        return {"message": message.strip(), "url": "/files/" + name}

    def log_message(self, fmt, *args):
        print(fmt % args)


if __name__ == "__main__":
    print("DYNO Studio: http://127.0.0.1:8765")
    ThreadingHTTPServer(("127.0.0.1", 8765), Handler).serve_forever()
