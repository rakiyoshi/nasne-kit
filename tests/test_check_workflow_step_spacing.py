"""Check workflow step spacing detection and fixes on synthetic workflows."""

import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location(
    "check_workflow_step_spacing",
    Path(__file__).resolve().parents[1] / "scripts/check-workflow-step-spacing.py",
)
SCRIPT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SCRIPT)

GOOD = """\
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0

      # Attached to the next step.
      - name: Script
        run: |
          echo one

          - not a step
          echo two

      - run: echo done
  other:
    steps:
    - run: echo flush

    - run: echo with key indent
"""


def lines(text):
    return text.splitlines(keepends=True)


class StepSpacingTest(unittest.TestCase):
    def test_accepts_one_blank_line_between_steps(self):
        problems, fixed = SCRIPT.check(lines(GOOD))
        self.assertEqual(problems, [])
        self.assertEqual("".join(fixed), GOOD)

    def test_fixes_missing_extra_and_leading_blank_lines(self):
        bad = (
            GOOD.replace("    steps:\n      - uses", "    steps:\n\n      - uses")
            .replace("fetch-depth: 0\n\n", "fetch-depth: 0\n")
            .replace("echo two\n\n", "echo two\n\n\n")
        )
        problems, fixed = SCRIPT.check(lines(bad))
        self.assertEqual(len(problems), 3)
        self.assertEqual("".join(fixed), GOOD)

    def test_repository_workflows_follow_the_rule(self):
        for path in SCRIPT.workflow_files(SCRIPT.ROOT):
            with self.subTest(path=path.name):
                problems, _ = SCRIPT.check(lines(path.read_text()))
                self.assertEqual(problems, [])


if __name__ == "__main__":
    unittest.main()
