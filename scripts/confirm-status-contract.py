#!/usr/bin/env python3
"""Manually capture four read-only status responses for private human review."""

import argparse
import json
import os
from pathlib import Path
import tempfile
import urllib.error
import urllib.parse
import urllib.request

MAX_RESPONSE_BYTES = 1024 * 1024


def origin(value):
    try:
        parsed = urllib.parse.urlsplit(value)
        if (
            parsed.scheme != "http"
            or not parsed.hostname
            or parsed.username is not None
            or parsed.password is not None
            or parsed.path not in ("", "/")
            or parsed.query
            or parsed.fragment
            or parsed.port == 0
            or any(character.isspace() for character in value)
            or "?" in value
            or "#" in value
        ):
            raise ValueError
    except ValueError:
        raise argparse.ArgumentTypeError("expected an HTTP origin, e.g. http://HOST:64210") from None
    return value.rstrip("/")


def hdd_id(value):
    if not value.isascii() or not value.isdecimal() or int(value) > 2**32 - 1:
        raise argparse.ArgumentTypeError("HDD ID must be an unsigned 32-bit integer")
    return int(value)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, message, headers, new_url):
        return None


def capture(base, disk_id, directory):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    for endpoint in ("boxNameGet", "boxStatusListGet", "HDDListGet", "HDDInfoGet"):
        query = f"?id={disk_id}" if endpoint == "HDDInfoGet" else ""
        request = urllib.request.Request(f"{base}/status/{endpoint}{query}", method="GET")
        try:
            response = opener.open(request, timeout=5)
        except urllib.error.HTTPError as error:
            error.close()
            raise
        with response:
            body = response.read(MAX_RESPONSE_BYTES + 1)
            if len(body) > MAX_RESPONSE_BYTES:
                raise ValueError("response exceeds 1 MiB")
        # Preserve the exact private response, including nonzero device errors.
        with (directory / f"{endpoint}.json").open("xb") as output:
            output.write(body)
        payload = json.loads(body)
        if not isinstance(payload, dict) or type(payload.get("errorcode")) is not int:
            raise ValueError(f"{endpoint}: expected an integer errorcode")
        print(f"{endpoint}: HTTP success, errorcode={payload['errorcode']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--confirm-read-only", action="store_true", required=True,
                        help="confirm manual access to a device you are authorized to inspect")
    parser.add_argument("origin", type=origin, help="HTTP status origin, including port 64210")
    parser.add_argument("hdd_id", type=hdd_id, help="disk ID to inspect; commonly 0, confirm in HDDListGet")
    args = parser.parse_args()
    os.umask(0o077)
    private = Path(__file__).resolve().parents[1] / ".local"
    private.mkdir(mode=0o700, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="status-contract-", dir=private))
    print(f"Private capture directory: {directory}")
    try:
        capture(args.origin, args.hdd_id, directory)
    except (OSError, ValueError):
        parser.exit(1, "Capture failed; inspect any private partial captures. No retry was made.\n")
    print("Compare these responses with docs/protocol/status-storage.md. Do not commit captures.")


if __name__ == "__main__":
    main()
