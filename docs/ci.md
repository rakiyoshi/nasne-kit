# CI scope and repository layout

Validation runs on pull requests, with native GitHub Actions `paths` filters.
Documentation-only changes do not start validation. A newer run cancels the
previous run of the same workflow for the same PR.

| Workflow | Changed inputs |
| --- | --- |
| Rust checks | `apps/api/`, `apps/mcp/`, `crates/`, Cargo manifests/lockfile, synthetic fixtures, API/MCP Dockerfiles, `.dockerignore` |
| TypeScript checks | `apps/web/`, `packages/api-client/`, Bun/TypeScript configuration, Web tests, fixtures, `.dockerignore`, plus the Rust API/SDK/proto and Cargo configuration used by browser tests |
| Protobuf checks | `proto/`, Buf configuration, committed Rust/TypeScript generated files, generation script, Bun dependencies |
| Python checks | `scripts/`, `tests/test_*.py` |
| Web screenshots | Web/client code, Bun/TypeScript configuration, capture tests and shared browser mocks, fixtures, Rust API/SDK/proto and Cargo configuration, screenshot publishing workflow/script/tests |
| Workflow checks | Workflow YAML and the step spacing checker/tests |

Each validation workflow also runs when its own YAML changes. Workflows that
install development tools also watch `mise.toml`. Browser tests and screenshots
watch `apps/mcp/Cargo.toml` because Cargo loads every workspace member's manifest;
MCP source-only changes run Rust checks without starting browser tests.
Each workflow installs only the development tools it uses.
Browser tests and screenshot captures use `ubuntu-24.04` to avoid unexpected OS
changes from `ubuntu-latest` affecting browser dependency installation.

Protobuf checks verify both generated outputs, even when only a generated file
is edited. Normal Rust and Web builds use committed generated files. A contract
change must include regenerated outputs; the Protobuf workflow rejects drift.

Validation does not run on `push` to `main` or when a PR is closed. Release
Drafter still updates draft release notes on `main` pushes. Image publishing runs
when a release is published, and screenshot publishing runs after successful PR
captures. These publishing workflows have their own concurrency rules.

Path-filtered workflows must not be configured as unconditional required status
checks: GitHub leaves a skipped workflow's required check pending, which blocks
unrelated PRs. If required checks are needed, use an always-running entry workflow
with change detection and conditional jobs before enabling that requirement.
See [GitHub's path filter documentation](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#onpushpull_requestpull_request_targetpathspaths-ignore).

## Layout decision

Keep the current component-based layout:

```text
apps/        api/ (Rust), mcp/ (Rust), web/ (TypeScript/Bun)
crates/      nasne-sdk/, nasne-proto/
packages/    api-client/
proto/       shared RPC contracts
tests/       browser tests, Python tests, shared synthetic fixtures
scripts/     development and CI helpers
```

CI filtering does not require moving files. Component paths already identify
the Rust and Web inputs, while shared contracts and browser integration tests
cross language boundaries regardless of directory layout.

If the number of independent language workspaces grows, a language-first layout
could put the Cargo workspace under `rust/` (`apps/` and `crates/`) and the Bun
workspace under `typescript/` (`apps/`, `packages/`, and Web tests). Keep shared
`proto/` and integration fixtures at the root. This would shorten some path
filters, but require updating Docker contexts, code generation outputs, fixture
paths, development commands, and documentation. It would still need explicit
cross-language filters for the API's browser consumers, so it does not justify
a migration for the current repository.
