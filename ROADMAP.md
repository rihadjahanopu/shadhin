# Shadhin Roadmap

Shadhin is built in the open. This roadmap describes project priorities, not
release dates or guaranteed delivery. Priorities may change as contributors,
users, and platform maintainers uncover new needs.

## Current priorities

### Reliability across desktop environments

- Improve installation, activation, upgrade, and removal diagnostics for each
  supported platform.
- Keep the platform support information aligned with tested environments and
  known limitations.
- Strengthen automated checks for native adapter behavior and packaging.

### Bengali typing quality

- Preserve consistent Avro-style phonetic, Probhat, and Jatiya behavior across
  native adapters.
- Improve focused tests for Bengali composition, Unicode normalization,
  dictionary ranking, and user vocabulary.
- Keep dictionary sources, generation steps, and license requirements
  transparent.

### Offline voice experience

- Make model setup, storage requirements, and integrity checks easier to
  understand.
- Continue evaluating recognition quality, abstention behavior, latency, and
  memory use on representative hardware.
- Keep voice processing local and model downloads explicit.

### Contributor experience

- Make development prerequisites and validation commands easier to follow.
- Keep architectural decisions and security invariants discoverable.
- Welcome focused contributions that improve tests, platform coverage, and
  Bengali language quality.

## Future directions

- Publish a browsable documentation website from version-controlled Markdown.
- Expand reproducible platform testing and installation validation.
- Improve accessibility, localization, and user-facing diagnostics.

## How priorities are chosen

User reports, reproducible bugs, platform coverage, Bengali language quality,
security, maintainability, and contributor effort all inform prioritization.
An item appearing here is not a commitment or an assigned task.

To propose a change, open a feature request using the repository's issue
templates. For implementation work, discuss substantial or cross-platform
changes before investing in a large pull request.

## Related project guidance

- [README](README.md) — product overview, supported platforms, and build commands.
- [Contributing](CONTRIBUTING.md) — engineering rules and local checks.
- [Security policy](SECURITY.md) — vulnerability reporting and security guarantees.
- [Architecture decisions](architecture/adr/README.md) — accepted design records.
