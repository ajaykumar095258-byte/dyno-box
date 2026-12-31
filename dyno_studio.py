#!/usr/bin/env python3
"""Local DYNO Studio bridge. Uses only Python stdlib and the repository Rust CLI."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json, subprocess, uuid, re, threading

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "studio_output"
OUT.mkdir(exist_ok=True)
HTML = ROOT / "studio.html"
FACTS = {}
FACTS_LOCK = threading.Lock()

class Handler(BaseHTTPRequestHandler):
    def send_json(self, status, data):
        raw = json.dumps(data, ensure_ascii=False).encode()
        self.send_response(status); self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw))); self.send_header("Access-Control-Allow-Origin", "same-origin")
        self.end_headers(); self.wfile.write(raw)
    def do_GET(self):
        if self.path.startswith("/files/"):
            name = self.path.split("?",1)[0].removeprefix("/files/")
            if not re.fullmatch(r"[a-f0-9]{32}\\.(bmp|gif)", name):
                self.send_error(404); return
            p = OUT / name
            if not p.is_file(): self.send_error(404); return
            raw=p.read_bytes(); self.send_response(200)
            self.send_header("Content-Type","image/bmp" if name.endswith(".bmp") else "image/gif")
            self.send_header("Content-Length",str(len(raw))); self.end_headers(); self.wfile.write(raw); return
        if self.path not in ("/","/studio.html"): self.send_error(404); return
        raw=HTML.read_bytes(); self.send_response(200); self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(raw))); self.end_headers(); self.wfile.write(raw)
    def do_POST(self):
        kind=self.path.removeprefix("/api/")
        try:
            data=json.loads(self.rfile.read(int(self.headers.get("Content-Length","0"))))
            if kind == "chat":
                prompt=str(data.get("message","")).strip()
                if not prompt or len(prompt.encode("utf-8")) > 4096:
                    raise ValueError("Message must contain 1–4096 UTF-8 bytes.")
                with FACTS_LOCK:
                    match=re.fullmatch(r"remember:\\s*(.*?)\\s*=\\s*(.+)", prompt, re.I)
                    if match:
                        question, answer = match.group(1).strip(), match.group(2).strip()
                        if not question or not answer or len(question.encode()) > 256 or len(answer.encode()) > 4096:
                            raise ValueError("Fact limits exceeded.")
                        FACTS[question] = answer
                        reply="Saved in DYNO session memory: " + question
                    else:
                        cmd=["cargo","run","--release","--","chat",prompt]
                        for question, answer in FACTS.items():
                            cmd.extend(["--fact", question, answer])
                        result=subprocess.run(cmd,cwd=ROOT,capture_output=True,text=True,timeout=60)
                        if result.returncode:
                            raise RuntimeError((result.stderr or result.stdout)[-1800:])
                        reply=result.stdout.strip()
                self.send_json(200,{"reply":reply}); return
            if kind not in ("image","video"):
                self.send_json(404,{"error":"Unknown endpoint"}); return
            prompt=str(data.get("prompt","")).strip()
            if not prompt or len(prompt)>300: raise ValueError("Prompt must be 1–300 characters.")
            name=uuid.uuid4().hex+(".bmp" if kind=="image" else ".gif")
            dest=OUT/name
            if kind=="image":
                w,h=map(int,data.get("size","512,512").split(","))
                cmd=["cargo","run","--release","--","image",str(dest),str(w),str(h),prompt]
            else:
                w,h,frames,fps=map(int,data.get("size","256,256,24,12").split(","))
                cmd=["cargo","run","--release","--","video",str(dest),str(w),str(h),str(frames),str(fps),prompt]
            result=subprocess.run(cmd,cwd=ROOT,capture_output=True,text=True,timeout=240)
            if result.returncode: raise RuntimeError((result.stderr or result.stdout)[-1800:])
            self.send_json(200,{"message":result.stdout.strip(),"url":"/files/"+name})
        except Exception as exc: self.send_json(400,{"error":str(exc)})
    def log_message(self, fmt, *args): print(fmt % args)

if __name__=="__main__":
    print("DYNO Studio: http://127.0.0.1:8765")
    ThreadingHTTPServer(("127.0.0.1",8765),Handler).serve_forever()
