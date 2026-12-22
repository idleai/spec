"""Compare literal results and selected errors to pinned implementations or test doubles."""

import argparse
import json
import os
import re
import subprocess
import tempfile
import time
from pathlib import Path

import redis
import yaml

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / "data" / "checkouts"


def report(actual, case, value):
    if case in actual:
        raise ValueError(f"Duplicate observation {case}")
    actual[case] = value


def redis_cases(executable, actual):
    with tempfile.TemporaryDirectory() as work:
        socket = Path(work) / "local.sock"
        server = subprocess.Popen(
            [
                executable,
                "--dir",
                work,
                "--port",
                "0",
                "--unixsocket",
                socket,
                "--save",
                "",
                "--appendonly",
                "no",
            ],
            stdout=subprocess.DEVNULL,
        )
        try:
            for _ in range(200):
                if socket.exists():
                    break
                time.sleep(0.02)
            client = redis.Redis(
                unix_socket_path=str(socket),
                protocol=2,
                decode_responses=True,
                single_connection_client=True,
            )
            # Keep wire replies such as OK and integer zero distinct from Python booleans.
            client.response_callbacks.clear()

            def command(line, case=None):
                result = client.execute_command(*line.split())
                if case:
                    report(actual, case, result)
                return result

            command("SET k value", "replace-value.replace")
            command("SET lease value")
            command("EXPIRE lease 0 GT", "compare-zero-deadlines.later")
            command("TTL lease", "compare-zero-deadlines.retained")
            command("EXPIRE lease 0 LT", "compare-zero-deadlines.earlier")
            command("TTL lease", "compare-zero-deadlines.deleted")
            command("SET lease value EX 3600")
            deadline = command("EXPIRETIME lease")
            command("EXPIRE lease 0 GT", "shorten-live-lease.later")
            if command("EXPIRETIME lease") != deadline:
                raise AssertionError("Rejected EXPIRE GT changed the deadline")
            command("EXPIRE lease 0 LT", "shorten-live-lease.earlier")
            command("TTL lease", "shorten-live-lease.absent")
            command("SET large 9223372036854775808", "reject-oversized-balance.store")
            try:
                command("INCRBY large -1")
            except redis.ResponseError as error:
                if "not an integer" not in str(error):
                    raise
            else:
                raise AssertionError("Expected the stored integer to be rejected before addition")
            command("GET large", "reject-oversized-balance.verify")
            command("WATCH balance", "increment-watched-counter.watch")
            command("MULTI", "queue-increment.begin")
            command("INCR balance", "queue-increment.queue")
            command("EXEC")
            command("MULTI")
            command("DISCARD", "discard-writes.cancel")
            command("MULTI", "handle-transaction-errors.begin")
            try:
                command("INCR")
            except redis.ResponseError:
                pass
            try:
                command("EXEC")
            except redis.ResponseError:
                pass
            command("WATCH balance")
            command("UNWATCH", "abandon-watch.watch")
            command("GETDEL k")
            command("GETDEL k", "consume-value.again")
            command("SET session token EX 30")
            command("GETEX session EX 60")
            command("GETDEL session")
            command("GET session", "renew-session.absent")
            client.set("src", "value")
            payload = client.execute_command("DUMP", "src", NEVER_DECODE=True)
            report(
                actual, "restore-record.restore", client.execute_command("RESTORE", "dst", 0, payload)
            )
            try:
                command("RESTORE dst 0 not-a-dump")
            except redis.ResponseError as error:
                if "BUSYKEY" not in str(error):
                    raise
            else:
                raise AssertionError("Expected BUSYKEY before payload validation")
            if command("GET dst") != "value":
                raise AssertionError("RESTORE changed the occupied destination")
            command("HSETNX h qty 1")
            command("HSETNX h qty 2", "initialize-field.repeat")
            command("PFADD day visitor")
            command("PFMERGE week day", "weekly-reach.pfmerge")
            command("SET zero 0")
            try:
                command("DECRBY zero -9223372036854775808")
            except redis.ResponseError:
                pass
            else:
                raise AssertionError("Expected a signed overflow")
            command("GET zero", "reject-minimum-debit.read")
            for stream in ("ack", "claim", "retained", "deleted"):
                command(f"XADD {stream} 1-0 k v")
                for group in ["g", "second"] if stream in ("retained", "deleted") else ["g"]:
                    command(
                        f"XGROUP CREATE {stream} {group} 0-0",
                        "open-group.xgroup-create" if stream == "claim" else None,
                    )
                    command(f"XREADGROUP GROUP {group} old COUNT 1 STREAMS {stream} >")
            command("XACK ack g 1-0", "acknowledge-entry.acknowledge")
            command("XACK ack g 1-0", "acknowledge-entry.repeat")
            command("XAUTOCLAIM claim g new 0 0-0")
            command("XACK claim g 1-0")
            report(actual, "handoff-idle-work.verify", command("XPENDING claim g")[0])
            command("XACKDEL retained g ACKED IDS 1 1-0", "retain-until-acked.xackdel")
            command("XACKDEL retained second ACKED IDS 1 1-0", "retain-until-acked.second")
            command("XRANGE retained - +", "retain-until-acked.last")
            command("XDEL deleted 1-0")
            command("XACKDEL deleted g ACKED IDS 1 1-0", "ack-deleted-payload.xackdel")
            command("XACKDEL deleted second ACKED IDS 1 1-0", "ack-deleted-payload.release")
            client.execute_command("SET", "bits", "")
            for offset, case, size in [(63, "extend", "length"), (0, "repeat", "verify")]:
                command(f"BITFIELD bits OVERFLOW FAIL SET u1 {offset} 2", f"grow-on-overflow.{case}")
                command("STRLEN bits", f"grow-on-overflow.{size}")
            for mode, name in [("WRAP", "wrap"), ("SAT", "saturate"), ("FAIL", "refuse")]:
                client.execute_command("SET", "byte", b"\xff")
                command(
                    f"BITFIELD byte OVERFLOW {mode} INCRBY u8 0 1", f"compare-overflow-policies.{name}"
                )
            client.close()
        finally:
            server.terminate()
            server.wait(timeout=10)


def pandas_cases(executable, actual):
    code = """
import json, operator, numpy as np, pandas as pd
mask = pd.array([True,False,None], dtype="boolean")
dates = np.array(["NaT",1,2], dtype="datetime64[ns]")
results = {}
for op, name in [(operator.and_,"conjunction"), (operator.or_,"disjunction"), (operator.xor,"difference")]:
    results["compare-unknown-masks." + name] = op(mask,pd.NA).to_numpy(dtype=object,na_value=None).tolist()
    for a,b in [(mask,dates),(dates,mask)]:
        try: op(a,b)
        except TypeError: pass
        else: raise ValueError("expected TypeError")
frame=pd.DataFrame({"count":pd.array([1,None],dtype="Int64")})
results["validate-result.assert-frame-equal"] = pd.testing.assert_frame_equal(frame, frame.copy())
orders = pd.DataFrame({"customerId": [1, 2]})
customers = pd.DataFrame({"customerId": [1, 1]})
try:
    orders.merge(customers, how="left", validate="many_to_one")
except pd.errors.MergeError:
    pass
else:
    raise AssertionError("Expected MergeError for duplicate customers")
orders.merge(customers.drop_duplicates(), how="left", validate="many_to_one")
missing = pd.DataFrame({"customerId": pd.array([None], dtype="Int64")})
missing.merge(missing, how="left", validate="many_to_one")
try:
    missing.merge(pd.concat([missing, missing]), how="left", validate="many_to_one")
except pd.errors.MergeError:
    pass
else:
    raise AssertionError("Expected MergeError for duplicate missing keys")
for op in (operator.and_, operator.or_, operator.xor):
    for values in (pd.array([], dtype="boolean"), mask):
        try:
            op(values, 1)
        except TypeError:
            pass
        else:
            raise AssertionError(f"{op.__name__} accepted an integer operand")
print(json.dumps(results))
"""
    actual.update(json.loads(subprocess.check_output([executable, "-c", code])))


def compose_cases(executable, actual):
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        spec = folder / "compose.yaml"
        env = {
            "PATH": os.environ["PATH"],
            "HOME": work,
            "DOCKER_CONFIG": work,
            "DOCKER_HOST": f"unix://{work}/absent.sock",
        }

        def config(*args):
            return subprocess.check_output(
                [executable, "config", *args], cwd=folder, env=env, text=True
            ).splitlines()

        spec.write_text("name: study\nservices:\n  api:\n    image: service:v1\n")
        report(actual, "validate-project.validate", config("--quiet") == [])
        test = (SOURCES / "docker-compose/cmd/compose/config_test.go").read_text()
        fixture = test.split("func TestRunConfigImagesListsImageVolumes", 1)[1].split(chr(96), 2)[1]
        spec.write_text(fixture)
        report(actual, "inspect-image-volumes.inspect", config("--images"))


def go_cases(actual):
    for repo, files in [
        ("docker-compose", {"pkg/compose": "compose.go", "cmd/compose": "wait_timeout.go"}),
        (
            "kubernetes",
            {
                "pkg/controller/job": "retry.go",
                "plugin/pkg/admission/limitranger": "limits.go",
                "staging/src/k8s.io/kubectl/pkg/scale": "scale.go",
            },
        ),
    ]:
        checkout = (SOURCES / repo).resolve()
        with tempfile.TemporaryDirectory() as work:
            overlay = Path(work) / "overlay.json"
            paths = {
                str(checkout / folder / "zz_blueprint_test.go"): str(ROOT / "tools/probes" / file)
                for folder, file in files.items()
            }
            overlay.write_text(json.dumps({"Replace": paths}))
            log = subprocess.check_output(
                [
                    "go",
                    "test",
                    "-count=1",
                    "-v",
                    "-overlay",
                    overlay,
                    "-run",
                    "^TestBlueprintOutputs$",
                    *["./" + f for f in files],
                ],
                cwd=checkout,
                text=True,
            )
            for case, value in re.findall(r"^BLUEPRINT (\S+) (\S+)$", log, re.MULTILINE):
                report(actual, case, json.loads(value))


def runner_cases(worker, inputs, actual):
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        subprocess.run(
            ["dotnet", "build", ROOT / "tools/probes/runner", "--artifacts-path", folder, "-v:q"],
            check=True,
        )
        paths = []
        for index, content in enumerate(inputs.values()):
            path = folder / f"assignment-{index}"
            path.write_bytes(content.encode("utf-8"))
            paths.append(path)
        output = subprocess.check_output(
            ["dotnet", folder / "bin/Parser/debug/Parser.dll", worker.resolve(strict=True), *paths],
            text=True,
        )
        for case, line in zip(inputs, output.splitlines(), strict=True):
            report(actual, case, json.loads(line))


def main(options):
    actual = {}
    redis_cases(options.redis.resolve(), actual)
    pandas_cases(options.pandas_python.absolute(), actual)
    compose_cases(options.compose.resolve(), actual)
    go_cases(actual)
    expected = {}
    assignments = {}
    for index in sorted((ROOT / "examples").glob("*/coverage.tsv")):
        main = yaml.safe_load((index.parent / "main.yaml").read_text())
        for feature in main["features"].values():
            for flow, body in feature["flows"].items():
                for entry in body.get("steps", []):
                    name, call = next(iter(entry.items()))
                    if isinstance(call, dict) and "result" in call.get("expect", {}):
                        case = flow + "." + name
                        report(expected, case, call["expect"]["result"])
                        if call.get("perform") == "parseAssignments":
                            assignments[case] = call["inputs"]["contents"]["value"]
    runner_cases(options.runner_worker, assignments, actual)
    if actual.keys() != expected.keys():
        raise ValueError(f"Unmatched scenarios {actual.keys() ^ expected.keys()}")
    for key, observed in sorted(actual.items()):
        if json.dumps(observed, sort_keys=True) != json.dumps(expected[key], sort_keys=True):
            raise ValueError(f"{key} expected {expected[key]!r}, got {observed!r}")
        print(key, json.dumps(observed))
    print(f"Matched {len(expected)} literal outcomes.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--redis", type=Path, required=True)
    parser.add_argument("--compose", type=Path, required=True)
    parser.add_argument("--pandas-python", type=Path, required=True)
    parser.add_argument(
        "--runner-worker", type=Path,
        default=SOURCES / "github-actions-runner/src/Test/bin/Debug/net8.0/Runner.Worker.dll",
        help="Runner.Worker.dll built from the pinned checkout with its dependencies alongside",
    )
    main(parser.parse_args())
