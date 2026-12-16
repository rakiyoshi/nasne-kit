"""All network access in these tests targets a synthetic loopback HTTP server."""

import argparse
import contextlib
import http.server
import importlib.util
import io
from pathlib import Path
import tempfile
import threading
import unittest
import urllib.error

SPEC = importlib.util.spec_from_file_location(
    "confirm_status_contract", Path(__file__).resolve().parents[1] / "scripts/confirm-status-contract.py"
)
SCRIPT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SCRIPT)


class CaptureTest(unittest.TestCase):
    def test_rejects_invalid_arguments_without_requests(self):
        for value in ("", "host", "https://host", "http://user:secret@host", "http://host/path",
                      "http://host/?q=1", "http://host/#part", "http://host:0", "http://host:bad"):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                SCRIPT.origin(value)
        self.assertEqual(SCRIPT.origin("http://127.0.0.1:64210/"), "http://127.0.0.1:64210")
        for value in ("-1", "1?other=1", "4294967296", "1.0", "", "١"):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                SCRIPT.hdd_id(value)
        self.assertEqual(SCRIPT.hdd_id("4294967295"), 2**32 - 1)

    def test_capture_requests_and_error_handling(self):
        for mode in ("success", "redirect", "oversize", "invalid", "device_error"):
            paths = []

            class Handler(http.server.BaseHTTPRequestHandler):
                def do_GET(self):
                    paths.append(self.path)
                    body = b'{"errorcode":0,"synthetic":true}'
                    if mode == "device_error":
                        body = b'{"errorcode":987}'
                    elif mode == "oversize":
                        body = b"x" * (SCRIPT.MAX_RESPONSE_BYTES + 1)
                    elif mode == "invalid":
                        body = b'{"errorcode":"0"}'
                    self.send_response(302 if mode == "redirect" else 200)
                    self.send_header("Location", "/must-not-follow")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)

                def log_message(self, *_args):
                    pass

            with self.subTest(mode=mode), http.server.HTTPServer(("127.0.0.1", 0), Handler) as server:
                worker = threading.Thread(target=server.serve_forever)
                worker.start()
                try:
                    with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
                        destination = Path(directory)
                        base = f"http://127.0.0.1:{server.server_port}"
                        if mode in ("success", "device_error"):
                            SCRIPT.capture(base, 7, destination)
                            self.assertEqual(paths, ["/status/boxNameGet", "/status/boxStatusListGet",
                                                     "/status/HDDListGet", "/status/HDDInfoGet?id=7"])
                            self.assertEqual(len(list(destination.iterdir())), 4)
                            self.assertIn(b'"errorcode":', (destination / "HDDInfoGet.json").read_bytes())
                        else:
                            with self.assertRaises((ValueError, urllib.error.HTTPError)):
                                SCRIPT.capture(base, 7, destination)
                            self.assertEqual(paths, ["/status/boxNameGet"])
                finally:
                    server.shutdown()
                    worker.join()


if __name__ == "__main__":
    unittest.main()
