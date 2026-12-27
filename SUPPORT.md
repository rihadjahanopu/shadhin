# Support

Thanks for using Shadhin! Follow these steps to find quick answers or route bug reports clearly.

> বাংলায় সংক্ষিপ্ত গাইড ও দ্রুত শুরু দেখতে [README.bn.md](README.bn.md) পড়ুন।

## Before Asking for Help

1. Check [README.md](README.md) (especially **Quick Start** and **Troubleshooting**) or [README.bn.md](README.bn.md).
2. Search existing [issues](https://github.com/rihadjahanopu/shadhin/issues) to see if the symptom is already tracked.
3. Run the relevant diagnostic command below and review its output for private information before sharing it.

## Diagnostic Commands by Platform

| Scenario | Command |
| :--- | :--- |
| General GUI & host environment | `shadhin --doctor --json` *(or `make doctor`)* |
| Linux input-method activation | `./packaging/activation/linux-activate.sh --doctor` |
| Windows TSF registration & profile | `powershell -ExecutionPolicy Bypass -File .\windows-activate.ps1 -Doctor` |
| macOS IMK bundle & permissions | `./packaging/activation/macos-activate.sh --doctor` |
| Offline voice models & microphone | `bangla_voice_cli doctor` |

## Choose the Right Form

- **Bug Report** — IME glitches, crashes, layout mismatches, voice capture issues, or installer failures. Include Shadhin version, install source, OS/desktop environment, active backend, affected app, steps to reproduce, and sanitized diagnostics. For typing bugs, include the active layout and Roman key sequence.
- **Feature Request** — Ideas for typing UX, language accuracy, layouts, themes, or platform support. Describe the user problem and affected platforms; discuss large changes before opening a big pull request.
- **Performance Issue** — Typing latency, voice decoding slowdowns, or unexpected memory usage (include `make bench` metrics and hardware specs).
- **Security Vulnerability** — Do **not** open a public issue; report privately using [SECURITY.md](SECURITY.md).

## Protect Your Privacy

Before posting logs or screenshots, remove usernames, private file paths, typed text from other apps, microphone recordings, access tokens, passwords, and private keys.
