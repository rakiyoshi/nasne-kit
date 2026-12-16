"""Check drift detection without network access or installed generators."""

import contextlib
import importlib.util
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "check_generated", Path(__file__).resolve().parents[1] / "scripts/check-generated.py"
)
SCRIPT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SCRIPT)


class GeneratedCodeTest(unittest.TestCase):
    def test_detects_changed_missing_and_extra_files_without_modifying_checkout(self):
        for mode in ("same", "changed", "missing", "extra"):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                output = SCRIPT.OUTPUTS[0] / "message.rs"
                path = root / output
                path.parent.mkdir(parents=True)
                if mode != "missing":
                    path.write_bytes(b"changed" if mode == "changed" else b"generated")
                if mode == "extra":
                    (path.parent / "stale.rs").write_bytes(b"stale")

                def generate(command, **_kwargs):
                    target = Path(command[-1]) / output
                    target.parent.mkdir(parents=True)
                    target.write_bytes(b"generated")

                before = SCRIPT.snapshot(root)
                with patch.object(SCRIPT, "ROOT", root), \
                        patch.object(SCRIPT.subprocess, "run", side_effect=generate), \
                        contextlib.redirect_stdout(io.StringIO()):
                    if mode == "same":
                        SCRIPT.main()
                    else:
                        with self.assertRaisesRegex(SystemExit, "out of date"):
                            SCRIPT.main()
                self.assertEqual(SCRIPT.snapshot(root), before)

    def test_generation_failure_is_not_treated_as_success(self):
        with patch.object(SCRIPT.subprocess, "run", side_effect=subprocess.CalledProcessError(1, "buf")):
            with self.assertRaises(subprocess.CalledProcessError):
                SCRIPT.main()


if __name__ == "__main__":
    unittest.main()
