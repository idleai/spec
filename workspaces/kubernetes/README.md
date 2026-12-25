# Two Kubernetes products share a label parser

Start at [workspace.yaml](workspace.yaml). It names the products and shows which modules they use. This example covers one decision in the Kubernetes monorepo. It does not attempt to specify either product in full.

Consider the selector `tier in web`. The [label parser](modules/labels.yaml) requires parentheses around the values. Both products call the same parser. The error has a different consequence in each product.

| Product | What happens on a parse error | Implementation |
|---|---|---|
| [kubectl](kubectl/main.yaml) | `kubectl top pod` stops before querying discovery or metrics. | [RunTopPod](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/staging/src/k8s.io/kubectl/pkg/cmd/top/top_pod.go#L213-L230) |
| [kube-apiserver](apiserver/main.yaml) | The authorizer receives the parsing error and no label requirements. | [Request attributes](https://github.com/kubernetes/kubernetes/blob/0e29604183f53c11154cbe6d48b7a4ab79f06fd4/staging/src/k8s.io/apiserver/pkg/endpoints/filters/authorization.go#L263-L274) |

The [kubectl spec](kubectl/main.yaml) names the module in `use: labels@parse-label-selector` and `perform: labels@parseLabels`. The [API server spec](apiserver/main.yaml) uses the short forms `use: parse-label-selector` and `perform: parseLabels`. Both resolve to the same flow and query in [labels](modules/labels.yaml).

Search for `parse-failure` in the two product files to compare the outcomes. The query inherits the error from the `parse-selector` template with `extends: parse-selector`. Both products provide their own definition of the `client` role.

## Check the example

Run from the repository root. The compiler only needs these four YAML files.

```sh
cargo run --locked -- check workspaces/kubernetes
cargo run --locked -- check workspaces/kubernetes --product kubectl
```

## Count source lines

With the [pinned commit](../../examples/ANALYSIS.md#reviewing-the-evidence-locally) available under `data/checkouts/kubernetes`, run the following from the repository root.

```sh
cargo run --locked --release -p spec-reconciler -- coverage workspaces/kubernetes/workspace.yaml \
  --project kubernetes --revision 0e29604183f53c11154cbe6d48b7a4ab79f06fd4
```

The CLI links 18 product-specific lines plus 29 shared lines. The API server links 10 product-specific lines plus the same 29. The repository total is **57 distinct lines** across both products. The percentage uses all 605,334 eligible lines in the Kubernetes profile. These counts measure links to code, regardless of whether the corresponding paths have been tested.
