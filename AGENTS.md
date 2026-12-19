# Repository language

Use English for all repository-authored text, including documentation, code comments, user-facing messages, commit messages, and pull request titles and descriptions.

# GitHub Actions workflows

In `.github/workflows/*.yml`, separate each step from the previous one with exactly one blank line, and put no blank line between `steps:` and the first step. Comments attached to a step stay directly above it, after the blank line. Run `python3 scripts/check-workflow-step-spacing.py` to check, or add `--fix` to rewrite the files. CI runs the check on pull requests that change workflows.
