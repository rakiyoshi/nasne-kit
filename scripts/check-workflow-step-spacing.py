"""Require exactly one blank line between steps in GitHub Actions workflows.

The first step follows `steps:` directly. Every later step, including any
comment lines attached to it, is separated from the previous step by exactly
one blank line. Pass --fix to rewrite the files in place.
"""

from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github/workflows"
STEPS_KEY = re.compile(r"^(\s*)steps:\s*(#.*)?$")


def indent(line):
    return len(line) - len(line.lstrip(" "))


def is_blank(line):
    return not line.strip()


def is_comment(line):
    return line.lstrip().startswith("#")


def step_starts(lines):
    """Yield (steps-key index, [step start indexes]) for each steps block."""
    index = 0
    while index < len(lines):
        match = STEPS_KEY.match(lines[index])
        if not match:
            index += 1
            continue
        key_index, key_indent = index, len(match.group(1))
        index += 1
        while index < len(lines) and (is_blank(lines[index]) or is_comment(lines[index])):
            index += 1
        if index >= len(lines) or not lines[index].lstrip().startswith("- "):
            continue
        item_indent = indent(lines[index])
        if item_indent < key_indent:
            continue
        starts = []
        while index < len(lines):
            line = lines[index]
            if not is_blank(line) and not is_comment(line):
                if indent(line) < item_indent:
                    break
                if indent(line) == item_indent:
                    if not line.lstrip().startswith("- "):
                        break
                    starts.append(index)
            index += 1
        yield key_index, starts


def leading_start(lines, start, floor):
    """Move a step's start up over the comment lines directly above it."""
    while start - 1 > floor and is_comment(lines[start - 1]):
        start -= 1
    return start


def check(lines):
    """Return (problems, fixed lines)."""
    problems, removals, insertions = [], set(), set()
    for key_index, starts in step_starts(lines):
        for position, start in enumerate(starts):
            start = leading_start(lines, start, key_index)
            blanks = []
            cursor = start - 1
            while cursor > key_index and is_blank(lines[cursor]):
                blanks.append(cursor)
                cursor -= 1
            wanted = 0 if position == 0 else 1
            if len(blanks) == wanted:
                continue
            if wanted:
                problems.append(f"line {start + 1}: separate this step from the previous one with one blank line")
            else:
                problems.append(f"line {start + 1}: remove the blank line before the first step")
            removals.update(blanks)
            if wanted:
                insertions.add(start)
    fixed = []
    for index, line in enumerate(lines):
        if index in insertions:
            fixed.append("\n")
        if index not in removals:
            fixed.append(line)
    return problems, fixed


def workflow_files(root):
    directory = root / ".github/workflows"
    return sorted(path for pattern in ("*.yml", "*.yaml") for path in directory.glob(pattern))


def main(argv):
    fix = "--fix" in argv
    failed = False
    for path in workflow_files(ROOT):
        lines = path.read_text().splitlines(keepends=True)
        problems, fixed = check(lines)
        if not problems:
            continue
        relative = path.relative_to(ROOT)
        if fix:
            path.write_text("".join(fixed))
            print(f"Fixed step spacing in {relative}")
            continue
        failed = True
        for problem in problems:
            print(f"::error file={relative}::{relative} {problem}")
    if failed:
        print("Run `python3 scripts/check-workflow-step-spacing.py --fix` to fix step spacing.")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
