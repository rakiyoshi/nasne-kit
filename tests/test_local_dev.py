import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "dev-local.sh"


class LocalDevTests(unittest.TestCase):
    def run_workflow(self, docker_status):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            log = root / "calls"
            docker = root / "docker"
            docker.write_text('''#!/bin/sh
printf '%s\n' "docker $*" >> "$CALL_LOG"
test "$NASNE_DEVICE_ID" = synthetic || exit 61
test "$NASNE_ORIGIN" = http://synthetic-device:64210 || exit 62
test "$NASNE_API_TOKEN" = synthetic-test-token-00000000000000 || exit 63
test "$WSLENV" = EXISTING:NASNE_DEVICES:NASNE_DEVICE_ID:NASNE_ORIGIN:NASNE_MEDIA_ORIGIN:NASNE_SCHEDULE_ORIGIN:NASNE_API_TOKEN:NASNE_API_WRITE_TOKEN || exit 64
exit "$DOCKER_STATUS"
''')
            bun = root / "bun"
            bun.write_text('''#!/bin/sh
printf '%s\n' "bun $*" >> "$CALL_LOG"
test "$NASNE_API_ORIGIN" = http://127.0.0.1:8080 || exit 65
test "$NASNE_API_TOKEN" = synthetic-test-token-00000000000000 || exit 66
''')
            for executable in (docker, bun):
                executable.chmod(0o700)
            result = subprocess.run(
                ["sh", str(SCRIPT)],
                env={
                    **os.environ,
                    "PATH": f"{root}:{os.environ['PATH']}",
                    "CALL_LOG": str(log),
                    "DOCKER_STATUS": str(docker_status),
                    "WSLENV": "EXISTING",
                    "NASNE_DEVICE_ID": "synthetic",
                    "NASNE_ORIGIN": "http://synthetic-device:64210",
                    "NASNE_API_ORIGIN": "http://127.0.0.1:8080",
                    "NASNE_API_TOKEN": "synthetic-test-token-00000000000000",
                },
                capture_output=True,
                text=True,
                check=False,
            )
            return result.returncode, log.read_text().splitlines()

    def test_starts_only_api_then_web_with_shared_environment(self):
        code, calls = self.run_workflow(0)
        self.assertEqual(code, 0)
        self.assertEqual(calls, [
            "docker compose up --build -d nasne-api",
            "bun run --no-env-file dev",
        ])

    def test_docker_failure_stops_before_starting_web(self):
        code, calls = self.run_workflow(17)
        self.assertEqual(code, 17)
        self.assertEqual(calls, ["docker compose up --build -d nasne-api"])
