"""Plan Windows builds from main's first-parent history. Python 3.11+."""
import argparse
import json
import os
import subprocess
import tomllib
from pathlib import Path

BASE = "ed1f05e73036fd4b0f8c64bd8ffa17603de261ec"


def git(*args):
    return subprocess.check_output(["git", *args], encoding="utf-8").strip()


def versions(commits, manifests):
    """The package version marks the start of a series, e.g. 0.2.0."""
    series = (0, 1)
    patch = 0
    for sha in commits:
        if sha in manifests:
            major, minor = series
            base = manifests[sha]
            choices = {(major, minor, 0), (major, minor + 1, 0), (major + 1, 1, 0)}
            if base not in choices:
                raise ValueError(f"{sha}: invalid series change from {series} to {base}")
            if base[:2] != series:
                series = base[:2]
                patch = 0
                yield sha, f"{series[0]}.{series[1]}.0"
                continue
        patch += 1
        yield sha, f"{series[0]}.{series[1]}.{patch}"


def plan(head, before=None):
    history = git("rev-list", "--first-parent", "--reverse", head).splitlines()
    start = history.index(BASE)
    if before and before != "0" * 40:
        first = history.index(before) + 1
        if first <= start:
            raise ValueError("Push predates the WindShell version baseline")
    else:
        first = len(history) - 1
    changes = git("log", "--first-parent", "--format=%H", f"{BASE}..{head}",
                  "--", "Cargo.toml").splitlines()
    manifests = {}
    for sha in changes:
        package = tomllib.loads(git("show", f"{sha}:Cargo.toml"))["package"]
        manifests[sha] = tuple(map(int, package["version"].split(".")))
    rows = dict(versions(history[start + 1:], manifests))
    rows[BASE] = "0.1.0"
    return [{"sha": sha, "version": rows[sha], "number": index}
            for index, sha in enumerate(history[first:], first + 1)]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before")
    parser.add_argument("--github", action="store_true")
    args = parser.parse_args()
    builds = plan("HEAD", args.before)
    print(json.dumps(builds, indent=2))
    if args.github:
        with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as out:
            print("builds=" + json.dumps(builds), file=out)
