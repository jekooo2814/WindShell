# Contributing to WindShell

WindShell is a Windows 11 desktop companion built with Rust, Win32 and a small C++ taskbar module. The project is in preview. Contributors can help with code, translations, documentation and hardware testing.

## Pick a change

- Search [open issues](https://github.com/newtsocute/WindShell/issues) before starting. Comment on an existing issue to coordinate work. Small fixes and documentation edits can go straight to a pull request.
- Discuss new features, dependencies, background services, permissions and changes to Explorer integration in an issue first. Describe the user problem, the proposed behavior and how to undo it.
- Report security problems through [private vulnerability reporting](https://github.com/newtsocute/WindShell/security/advisories/new). Keep personal data, credentials and real notification text out of public issues.
- Use English for public documentation, issue titles and pull request summaries. Keep the Russian guide and both UI languages current. Review the change respectfully and explain any requested revisions.

## Build and test

Use Windows 11 x64, stable Rust with the MSVC toolchain, Visual Studio 2022 Desktop development with C++ and the Windows SDK with C++/WinRT. Version tests use Python 3.11 or newer.

Fork the repository, create a focused branch from current main and run these checks at the repository root.

```powershell
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python -B -m unittest discover -s scripts
cargo build --release --locked
```

Exit any running Windbar before replacing its executable. For a first manual check, run `.\target\release\windbar.exe --safe` with the built-in profile. The [desktop smoke test](benchmarks/smoke.ps1) needs an interactive Windows session. Run only the ignored tests you have reviewed. Some can change device settings or access private notifications.

## Implementation rules

- Keep disk, network, sensor and device queries off the window thread. Reuse the existing animation and hover code. For performance changes, include the measurement method and before/after values.
- Preserve Explorer, desktop files and the user's settings. Make invasive effects opt-in, handle unavailable APIs and restore temporary changes on exit. Keep hardware-specific integrations behind capability checks.
- Explain ownership, lifetimes and cleanup around unsafe Win32 calls. Release handles, callbacks and timers on failure as well as success.
- Add English and Russian strings to `src/i18n.rs`. Check long labels, keyboard navigation and 100% and 150% scaling. Use `cargo test readme_screenshots -- --ignored` for sample captures in `target/screenshots`.
- Give new configuration fields backwards-compatible defaults. Test loading an older profile and saving changes without losing unrelated settings.
- Include regression tests where practical. Describe the Windows build, display setup, hardware and untested cases for platform-specific changes. Never commit local profiles, build outputs or private screenshots.

## Submit a pull request

Keep one logical change per PR. Explain the problem, summarize the fix, link the issue if one exists and list the checks you ran. Include anonymized screenshots for visible changes. Update user-facing documentation alongside behavior changes. Reviewers should check compatibility, recovery on failure and test coverage before merging.

Maintainers should squash related work into one main commit when it should ship together. Each first-parent commit on main gets a build number and, during preview, a public pre-release after checks pass. Leave version changes to the maintainer unless the PR starts a new series. See [release instructions](docs/RELEASING.md).
