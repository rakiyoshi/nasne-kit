# Repository language

Use English for all repository-authored text, including documentation, code comments, user-facing messages, commit messages, and pull request titles and descriptions.

# GitHub Actions workflows

In `.github/workflows/*.yml`, separate each step from the previous one with exactly one blank line, and put no blank line between `steps:` and the first step. Comments attached to a step stay directly above it, after the blank line. Run `python3 scripts/check-workflow-step-spacing.py` to check, or add `--fix` to rewrite the files. CI runs the check on pull requests that change workflows.

# Web screenshots

For Web PRs, reuse the loopback device in `tests/rpc/mock-nasne.mjs` via
`tests/rpc/mock-servers.ts`. No hardware, personal tokens or Docker are needed.
From the repository root with the mise tools installed, run:

```sh
mise exec -- bun install --frozen-lockfile
mise exec -- bun x playwright install chromium
mise exec -- bun run screenshots
```

Find full-page PNGs under `test-results/screenshots/` before the next run.
The HTML report at `playwright-report/screenshots/index.html` includes each PNG
as a test attachment. Run `mise exec -- bun x playwright show-report playwright-report/screenshots`
to browse it locally. Static hosting must include the entire report directory.
To capture one view, append `--project=mobile --grep guide` to the last command.
For interactive inspection, append `--debug` on a desktop with a display.
Keep ports 64211, 28080 and 25173 free. The guide uses today's JST date.
