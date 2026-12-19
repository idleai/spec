"""Run or reproduce the reviewed five-project behavior experiment from the repo root."""

import argparse
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

# Use the tree, which is identical across the local and PR commit histories.
SEED_TREE = "05161ffeed3b0e404ea8003059af425402abdae452124fdd0aeba39f4b543ae5"
ARCHIVE = Path("examples/reconciliation")
CLI = Path("target/release/spec-reconciler")
PROJECTS = ("docker-compose", "redis", "pandas", "kubernetes", "github-actions-runner")


def restore(relative, root):
    path = root / relative
    path.parent.mkdir(exist_ok=True, parents=True)
    path.write_bytes(subprocess.check_output(["git", "show", f"{SEED_TREE}:examples/{relative}"]))


def invoke(command):
    result = subprocess.run(command)
    # A behavioral run can be valid and below the line target.
    if result.returncode not in (0, 3):
        result.check_returncode()


def run(args, tmp):
    seeds = args.seeds or Path("examples/open-source.yaml")
    cache = args.cache
    selected = args.projects or PROJECTS
    if args.replay:
        if not args.seeds:
            seeds = tmp / "open-source.yaml"
            restore(seeds.name, tmp)
            for member in PROJECTS:
                for name in ("main.yaml", "model.yaml"):
                    restore(f"{member}/{name}", tmp)
        cache = tmp / "cache"
        cache.mkdir()
    for slug in selected:
        snapshot = json.loads((ARCHIVE / f"{slug}.json").read_text())
        if args.replay:
            for key, answer in snapshot["answers"].items():
                if not re.fullmatch("[a-f0-9]{64}", key):
                    raise ValueError("Invalid response digest")
                (cache / f"{key}.json").write_text(json.dumps(answer))
        command = [CLI, "--seeds", seeds, "--project", slug, "--out", args.out]
        settings = [
            "--behavior-only", "--model", "deepseek-v4-flash", "--jobs", "8",
            "--max-requests", "16", "--reasoning-effort", "xhigh", "--target", "95",
            "--cache", cache,
        ]
        for flow in snapshot["focus"]:
            settings.extend(["--focus", flow])
        if args.replay:
            settings.extend(["--offline", "--strategy", "decisions-v2"])
        invoke(command + settings)
        invoke(command + ["--verify"])
        report = json.loads((args.out / slug / "report.json").read_text())
        if args.replay:
            for field in ("package_sha256", "seed_sha256", "responses_sha256"):
                if report[field] != snapshot[field]:
                    raise ValueError(f"{slug} replay changed {field}")
    if set(selected) == set(PROJECTS):
        (args.out / "workspace.yaml").write_bytes(Path("examples/open-source.yaml").read_bytes())
        subprocess.run(["target/release/spec", "check", args.out / "workspace.yaml"], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--live", action="store_true", help="Propose changes to the current examples")
    mode.add_argument("--replay", action="store_true", help="Rebuild the archived proposals offline")
    parser.add_argument("--project", dest="projects", choices=PROJECTS, action="append")
    parser.add_argument("--seeds", type=Path, help="Path to an alternate seed manifest or directory")
    parser.add_argument("--cache", type=Path, default=Path("data/reconciler/cache"))
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    args.out = args.out or Path("build/replay" if args.replay else "build/behavior")
    if args.replay and args.out.exists() and any(args.out.iterdir()):
        parser.error("Use an empty output directory for a frozen replay")
    with TemporaryDirectory() as tmp:
        run(args, Path(tmp))


if __name__ == "__main__":
    main()
