# Building and releasing WindShell

## Version policy

The [version planner](../scripts/version.py) counts commits on the first-parent history of `main`. Build numbers start at 1 for the root commit. The version baseline is [ed1f05e](https://github.com/newtsocute/WindShell/commit/ed1f05e73036fd4b0f8c64bd8ffa17603de261ec), build 3, version `0.1.0`.

| Event | Example | Maintainer action |
| --- | --- | --- |
| Ordinary commit, including documentation | 0.1.0 → 0.1.1 | None |
| Larger update | 0.1.9 → 0.2.0 | Change the package series to 0.2.0 |
| First stable series | 0.2.7 → 1.1.0 | Explicitly change the package series to 1.1.0 |
| Next ordinary change | 1.1.0 → 1.1.1 | None |

A merge counts once. A push of several first-parent commits schedules a separate build for each. A failed build keeps its number. Retrying the same commit gives it the same version. Preserve main history and keep pushes within the GitHub Actions matrix limit of 256 jobs.

`Cargo.toml` and `Cargo.lock` record the series base. To start a new series, change the package version in `Cargo.toml`, run `cargo check --offline` with dependencies available, and commit the updated lockfile together with the manifest. Review the diff for unrelated changes. The patch must be zero. The next series increments the middle number, or increments the first number and sets the middle number to 1.

## Delivery

Pull requests run the version tests, formatting, Clippy, Rust tests and a Windows x64 package build. PR artifacts are for review. Only main in the upstream repository can publish. Each successful 0.x build creates a GitHub pre-release tagged `vX.Y.Z` at its exact commit. The ZIP contains the executable, license, both guides and a version manifest. A separate SHA-256 file accompanies it. The executable is unsigned.

For 1.x and later, pushes produce build artifacts only. To publish a stable release, review the main commit and its tests, select **Actions → Windows CI and releases → Run workflow**, select **main** and enable **stable**. During 0.x a manual run still produces a pre-release. For a failed run, retry the original workflow. Check existing release assets before retrying an interrupted upload. Existing releases are never overwritten.

## Local package

Use a full Git checkout, Python 3.11+, PowerShell 7 and the Windows build tools from [CONTRIBUTING.md](../CONTRIBUTING.md). Use a clean checkout so the files match the recorded commit.

```powershell
$build = python scripts/version.py | ConvertFrom-Json
./scripts/package.ps1 -Version $build.version -Number $build.number
```

The packaged executable under `target/package/build` has the calculated version in its Windows file properties. Find the ZIP and checksum in `target/dist`. A regular Cargo build skips packaging and Windows version stamping.
