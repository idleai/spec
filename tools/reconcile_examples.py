"""Run or reproduce the reviewed five-project behavior experiment from the repo root."""

import argparse
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

ARCHIVE = Path("examples/reconciliation")
# Each replay needs the exact product tree used to build the model prompts.
RUNS = {
    "v2": (ARCHIVE, "05161ffeed3b0e404ea8003059af425402abdae452124fdd0aeba39f4b543ae5"),
    "v3": (ARCHIVE / "decisions-v3", "c142bc55be08f4c4a2769f0aba0edcb08bc34469ebccfdba55b0ebfacf5f9b6f"),
}
CLI = Path("target/release/spec-reconciler")
PROJECTS = ("docker-compose", "redis", "pandas", "kubernetes", "github-actions-runner")


def version_header(data):
    # These pinned documents all start with a plain, unquoted format line.
    return re.sub(
        rb"\Aformat: (?:spec|idle-spec/0\.1)/(product|workspace)(?=\r?\n)",
        rb"format: idle-spec/0.1.1/\1",
        data,
    )


def replay_seeds(tree, source, selected, root):
    """Bring the pinned experiment inputs into the current grammar in a disposable copy."""
    manifest = source is None or source.is_file()
    if source is not None:
        entry = source if manifest else source / selected[0] / "main.yaml"
        data = entry.read_bytes()
        if version_header(data) == data:
            return source

    def read(relative):
        if source is None:
            result = subprocess.run(
                ["git", "show", f"{tree}:examples/{relative}"], capture_output=True
            )
            if result.returncode:
                raise SystemExit(
                    "Original replay inputs unavailable in Git. Use --seeds with the pre-review "
                    "manifest or directory described in examples/reconciliation/README.md."
                )
            return result.stdout
        folder = source.parent if manifest else source
        return (folder / relative).read_bytes()

    # A manifest resolves every member path even when --project selects only one.
    for member in PROJECTS if manifest else selected:
        folder = root / member
        folder.mkdir(exist_ok=True)
        entry = read(f"{member}/main.yaml")
        model = read(f"{member}/model.yaml")
        # In the two pinned trees the optional contracts block precedes features.
        # Preserve the YAML 1.2 scalars and the order used to build the prompts.
        legacy = re.search(rb"(?ms)^contracts:(.*?)(?=^features:)", entry)
        if legacy:
            model = b"action_templates:" + legacy[1] + model
            entry = entry[:legacy.start()] + entry[legacy.end():]
        (folder / "main.yaml").write_bytes(version_header(entry))
        (folder / "model.yaml").write_bytes(model)
    if not manifest:
        return root
    seeds = root / "open-source.yaml"
    data = read(seeds.name) if source is None else source.read_bytes()
    seeds.write_bytes(version_header(data))
    return seeds


def invoke(command):
    result = subprocess.run(command)
    # A behavioral run can be valid and below the line target.
    if result.returncode not in (0, 3):
        result.check_returncode()


def run(args, tmp):
    seeds = args.seeds or Path("examples/open-source.yaml")
    cache = args.cache
    selected = args.projects or PROJECTS
    archive, tree = RUNS[args.replay or "v3"]
    if args.replay:
        seeds = replay_seeds(tree, args.seeds, selected, tmp)
        cache = tmp / "cache"
        cache.mkdir()
    for slug in selected:
        snapshot = json.loads((archive / f"{slug}.json").read_bytes())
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
            settings.extend(["--offline", "--strategy", f"decisions-{args.replay}"])
        invoke(command + settings)
        invoke(command + ["--verify"])
        report = json.loads((args.out / slug / "report.json").read_bytes())
        if args.replay:
            for field in ("revision", "package_sha256", "seed_sha256", "responses_sha256"):
                if report[field] != snapshot[field]:
                    raise ValueError(f"{slug} replay changed {field}")
            if args.replay == "v3":
                published = {d["published"] for d in report["decisions"] if d["accepted"]}
                if published != set(snapshot["reviewed_checks"]):
                    raise ValueError(f"{slug} review does not match the published proposals")
    if set(selected) == set(PROJECTS):
        (args.out / "workspace.yaml").write_bytes(Path("examples/open-source.yaml").read_bytes())
        subprocess.run(["target/release/spec", "check", args.out / "workspace.yaml"], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--live", action="store_true", help="Propose changes to the current examples")
    mode.add_argument(
        "--replay", nargs="?", choices=RUNS, const="v2",
        help="Replay the original check-only run (v2) or the typed run (v3) offline",
    )
    parser.add_argument("--project", dest="projects", choices=PROJECTS, action="append")
    parser.add_argument("--seeds", type=Path, help="Path to an alternate seed manifest or directory")
    parser.add_argument("--cache", type=Path, default=Path("data/reconciler/cache"))
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    defaults = {None: "behavior", "v2": "replay", "v3": "replay-v3"}
    args.out = args.out or Path("build") / defaults[args.replay]
    if args.replay and args.out.exists() and any(args.out.iterdir()):
        parser.error("Use an empty output directory for a frozen replay")
    with TemporaryDirectory() as tmp:
        run(args, Path(tmp))


if __name__ == "__main__":
    main()
