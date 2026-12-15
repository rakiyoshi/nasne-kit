# nasne-kit

A collection of tools built on an independent SDK for nasne's LAN HTTP API, for use by AI clients, web browsers, external programs, and monitoring systems. This is an unofficial project with no manufacturer affiliation.

The goal is to inspect device status, storage, channels, programs, recordings, and reservations, then support program search and reservation creation and cancellation. The project targets personal homelab use without requiring any particular infrastructure.

## Current status

**Planning only. All components are unimplemented.** Build commands, startup commands, development tooling, and device connections are not available yet. Neither the private API nor RPC connectivity has been verified.

The first milestone is a read-only system that retrieves device status and HDD capacity from a mock with synthetic data and exposes them through the API, MCP, Web, and Exporter.

## Where to start

1. Read the [architecture and decisions](docs/architecture.md) for component responsibilities and dependency direction.
2. Start with Phase 0 in the [roadmap](docs/roadmap.md). Use its tasks and acceptance criteria to track progress.
3. Record evidence and verification results in the [protocol investigation notes](docs/protocol/README.md) when implementing nasne communication.

The next task is to verify RPC connectivity between a Rust server and Rust/browser clients using a minimal Protobuf contract, then establish code generation and build steps. See the roadmap for specific tasks.

## Development approach

- Use English for all repository-authored text, including documentation, code comments, user-facing messages, commit messages, and pull request titles and descriptions.
- Add directories, workspaces, and dependencies as working components become available. Do not publish empty crates or dummy responses for unimplemented features.
- Update the README status, usage instructions, and roadmap as features are implemented. Record reasons for technology changes in the design documents.
- Verify versions against official documentation and actual builds when adopting tools. Pin tool and generator versions, and commit application lockfiles.
- Keep regular tests and CI self-contained with synthetic fixtures and mocks. Distinguish device verification from mock-only checks.
- Do not commit raw device responses, real EPG data, recording history, actual IP addresses or hostnames, or credentials. Keep private investigation data in the ignored `.local/` directory.

## Scope

Start with device status and storage capacity, then add recording and reservation lists, program search, and reservation creation and cancellation. Video playback and downloads, DTCP-IP/DRM circumvention, and recording deletion are outside the initial scope. Automatic recording rules and multiple-device support are future extensions.

## License

[MIT](LICENSE). Check licenses when investigating third-party implementations; do not assume their source code can be reused. nasne-specific terms of use and the scope of manufacturer permission have not been verified.
