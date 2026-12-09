#!/usr/bin/env python3
"""Serve the Sedno web panel from a PC, with a fake /api/* in memory.

Lets the web panel be checked in a browser without the device. It serves the
page built from fw/firmware/web/src/ into fw/firmware/web/dist/; keep it
rebuilt with `npm run dev` there. The API mirrors fw/firmware/src/http.rs and
fw/core/src/api.rs.

    (cd fw/firmware/web && npm run dev)         # in another terminal
    python3 fw/tools/webmock.py                 # http://localhost:8080
    python3 fw/tools/webmock.py --host 0.0.0.0  # reachable from a phone
    python3 fw/tools/webmock.py --setup         # WiFi Setup Mode
    python3 fw/tools/webmock.py --no-card --images 300 --delay 400
"""

import argparse
import json
import random
import re
import threading
import time
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

WEB = Path(__file__).resolve().parent.parent / "firmware" / "web"
WEB_SRC = WEB / "src"
WEB_DIST = WEB / "dist"
DRIVE_COUNT = 4
MAX_LIST = 256  # the firmware truncates the list past this

SEED_IMAGES = [
    ("MERDOS.DSK", "MERDOS - sam system"),
    ("TRSDOS13.DSK", "TRSDOS 1.3"),
    ("GRY1.DSK", "Gry zręcznościowe"),
    ("GRY2.DSK", "Różne gry z TRS80"),
    ("GRY3.DSK", "Różne gry z TRS80"),
    ("GRY4.DSK", "Różne gry z TRS80"),
    ("DEMO.DSK", "Pokaz możliwości Meritum I"),
    ("BASIC.DSK", "Programy w BASIC-u z Bajtka i Komputera"),
    ("ASM_ZEUS.DSK", "Asembler ZEUS + przykłady"),
    ("PUSTY_SD.DSK", None),
]

FAKE_NETWORKS = [
    {"ssid": "Dom", "rssi": -48, "open": False},
    {"ssid": "Pracownia-2.4G", "rssi": -63, "open": False},
    {"ssid": "Kawiarnia Gość", "rssi": -77, "open": True},
    {"ssid": "UPC1234567", "rssi": -85, "open": False},
]


class Device:
    """The device state the API exposes, shared by the request threads."""

    def __init__(self, args):
        self.lock = threading.Lock()
        self.start = time.monotonic()
        self.setup = args.setup
        self.card = "no_card" if args.no_card else "ready"
        self.images = [
            {"name": n, "size": random.choice((89600, 179200, 204800, 358400)),
             "description": d}
            for n, d in SEED_IMAGES
        ]
        for i in range(len(self.images), args.images):
            self.images.append({
                "name": f"IMG{i:03d}.DSK",
                "size": 89600,
                "description": f"Wygenerowany obraz nr {i}" if i % 3 else None,
            })
        self.drives = [self.empty_drive() for _ in range(DRIVE_COUNT)]
        if not args.empty:
            self.mount(0, "MERDOS.DSK", False)
            self.mount(2, "GRY2.DSK", True)
            self.drives[0]["last_track"] = 17
            self.drives[0]["last_access_ms"] = 1200
        self.wifi = {"setup": self.setup, "mode": "client", "ssid": "Dom",
                     "connected": not self.setup,
                     "ip": None if self.setup else "192.168.1.42"}

    @staticmethod
    def empty_drive():
        return {"image": None, "description": None, "read_only": False,
                "last_track": None, "last_access_ms": None}

    def find(self, name):
        return next((i for i in self.images if i["name"] == name), None)

    def mount(self, drive, name, read_only):
        image = self.find(name)
        self.drives[drive] = {"image": name, "description": image["description"],
                              "read_only": read_only, "last_track": None,
                              "last_access_ms": None}

    def status(self):
        return {
            "version": "v0.3.0-mock",
            "uptime_ms": int((time.monotonic() - self.start) * 1000),
            "card": self.card,
            "drives": self.drives,
            "wifi": self.wifi,
        }


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, device, delay, web_dir, **kwargs):
        self.device = device
        self.delay = delay
        super().__init__(*args, directory=str(web_dir), **kwargs)

    def translate_path(self, path):
        # The built page sits alone in dist/; like the firmware, serve the
        # images it loads from src/.
        local = Path(super().translate_path(path))
        if local.parent == Path(self.directory) and local.name in ("bg.jpg", "logo.png"):
            return str(WEB_SRC / local.name)
        return str(local)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    # --- plumbing ---------------------------------------------------------

    def reply(self, code, value):
        body = json.dumps(value, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def error(self, code, message):
        self.reply(code, {"error": message})

    def body(self):
        length = int(self.headers.get("Content-Length") or 0)
        try:
            return json.loads(self.rfile.read(length) or b"null")
        except ValueError:
            return None

    def api(self, method):
        if not self.path.startswith("/api/"):
            return False
        if self.delay:
            time.sleep(self.delay / 1000)
        with self.device.lock:
            self.route(method, self.path.split("?")[0])
        return True

    def do_GET(self):
        if not self.api("GET"):
            super().do_GET()

    def do_PUT(self):
        if not self.api("PUT"):
            self.error(405, "method not allowed")

    def do_POST(self):
        if not self.api("POST"):
            self.error(405, "method not allowed")

    def do_DELETE(self):
        if not self.api("DELETE"):
            self.error(405, "method not allowed")

    # --- the API, as in http.rs ------------------------------------------

    def route(self, method, path):
        d = self.device
        drive_match = re.fullmatch(r"/api/drives/(\d+)", path)

        if method == "GET" and path == "/api/status":
            return self.reply(200, d.status())
        if method == "GET" and path == "/api/wifi":
            return self.reply(200, d.wifi)

        if method == "GET" and path == "/api/wifi/scan":
            if not d.setup:
                return self.error(409, "err_not_setup_mode")
            time.sleep(1.5)
            return self.reply(200, FAKE_NETWORKS)
        if method == "PUT" and path == "/api/wifi":
            if not d.setup:
                return self.error(409, "err_not_setup_mode")
            config = self.body()
            print("PUT /api/wifi:", config)
            if not isinstance(config, dict) or config.get("mode") not in (
                    "off", "access_point", "client"):
                return self.error(400, "err_bad_wifi_settings")
            return self.reply(200, {})

        if method == "POST" and path == "/api/reset":
            if d.setup:
                return self.error(503, "err_setup_mode")
            print("POST /api/reset")
            return self.reply(200, {})

        if path == "/api/images" or drive_match:
            if d.setup:
                return self.error(503, "err_setup_mode")
            if d.card != "ready":
                return self.error(503, "err_no_card")

        if method == "GET" and path == "/api/images":
            return self.reply(200, {"images": d.images[:MAX_LIST],
                                    "truncated": len(d.images) > MAX_LIST})

        if drive_match:
            drive = int(drive_match.group(1))
            if drive >= DRIVE_COUNT:
                return self.error(404, "err_bad_drive")
            if method == "DELETE":
                d.drives[drive] = d.empty_drive()
                return self.reply(200, {})
            if method == "PUT":
                sel = self.body()
                if not isinstance(sel, dict) or not isinstance(sel.get("image"), str):
                    return self.error(400, "err_bad_request")
                if not d.find(sel["image"]):
                    return self.error(404, "err_image_not_found")
                # As DriveTable::check_mount: shared only if all are R/O.
                read_only = bool(sel.get("read_only"))
                if any(i != drive and dr["image"]
                       and dr["image"].lower() == sel["image"].lower()
                       and not (dr["read_only"] and read_only)
                       for i, dr in enumerate(d.drives)):
                    return self.error(409, "err_image_in_use")
                d.mount(drive, sel["image"], read_only)
                return self.reply(200, {})

        self.error(404, "not found")


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--host", default="127.0.0.1")
    p.add_argument("--port", type=int, default=8080)
    p.add_argument("--setup", action="store_true", help="start in WiFi Setup Mode")
    p.add_argument("--no-card", action="store_true", help="no SD card inserted")
    p.add_argument("--empty", action="store_true", help="start with all drives empty")
    p.add_argument("--images", type=int, default=0,
                   help="pad the image list to this many entries")
    p.add_argument("--delay", type=int, default=0, help="API latency, ms")
    p.add_argument("--dir", type=Path, default=WEB_DIST,
                   help="serve the built page from this directory (default: web/dist)")
    args = p.parse_args()

    web_dir = args.dir.resolve()
    if not (web_dir / "index.html").is_file():
        p.exit(1, f"{web_dir}/index.html is missing: run `npm run dev` in {WEB}\n")
    handler = partial(Handler, device=Device(args), delay=args.delay, web_dir=web_dir)
    server = ThreadingHTTPServer((args.host, args.port), handler)
    print(f"Serving {web_dir} at http://{args.host}:{args.port}/")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
