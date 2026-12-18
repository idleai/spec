#!/bin/bash
set -eu
repo="$(realpath data/checkouts/docker-compose)"
tests="$(realpath "$(dirname "$0")")"
if [ -x data/analysis/tools/go/bin/go ]; then
    export PATH="$PWD/data/analysis/tools/go/bin:$PATH" GOPATH="$PWD/data/analysis/tools/gopath" GOCACHE="$PWD/data/analysis/tools/gocache"
fi
cd "$repo"
test "$(git rev-parse HEAD)" = 7edcb62705f7bb2e9fdce19bcf7d344309ea7ef5
overlay="$(mktemp)"
trap 'rm -f "$overlay"' EXIT
python3 - "$tests" > "$overlay" <<'PY'
import json
from pathlib import Path
import sys

folders = {"copy_test.go": "internal/containerops", "build_test.go": "internal/build"}
overlay = {}
for test in Path(sys.argv[1]).glob("*_test.go"):
    package = folders.get(test.name, "pkg/compose")
    overlay[str(Path.cwd() / package / ("spec_" + test.name))] = str(test)
print(json.dumps({"Replace": overlay}))
PY
go test -mod=readonly -count=1 -overlay "$overlay" -v -run '^TestSpec' ./pkg/compose ./internal/containerops ./internal/build
