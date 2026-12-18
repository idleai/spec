package compose

import (
	"slices"
	"testing"

	"github.com/compose-spec/compose-go/v2/types"
	"github.com/docker/compose/v5/internal/planning"
	"github.com/moby/moby/api/types/container"
)

func TestSpecChangingReplicaSet(t *testing.T) {
	for _, tc := range []struct {
		name              string
		desired           int
		current, obsolete []int
		created, removed  []string
		pre, post         int
	}{
		{"fresh", 3, nil, nil, []string{"service:app:1", "service:app:2", "service:app:3"}, nil, 1, 3},
		{"gap", 4, []int{1, 3}, nil, []string{"service:app:4", "service:app:5"}, nil, 0, 2},
		{"obsolete-low", 2, []int{3, 4}, []int{1}, nil, []string{"service:app:1"}, 0, 0},
		{"highest-current", 2, []int{4, 1, 3}, nil, nil, []string{"service:app:4"}, 0, 0},
		{"mixed-shrink", 1, []int{3, 4}, []int{1}, nil, []string{"service:app:1", "service:app:4"}, 0, 0},
	} {
		t.Run(tc.name, func(t *testing.T) {
			svc := types.ServiceConfig{Name: "app", Scale: &tc.desired, PreStart: []types.PreStartHook{{}}, PostStart: []types.ServiceHook{{}}}
			hash, err := serviceHashWithResolvedRefs(svc, nil)
			if err != nil {
				t.Fatal(err)
			}
			project := &types.Project{Name: "myproject", Services: types.Services{"app": svc}}
			observed := emptyObserved()
			for _, n := range tc.current {
				observed.Containers["app"] = append(observed.Containers["app"], observedServiceContainer("app", n, container.StateRunning, hash))
			}
			for _, n := range tc.obsolete {
				observed.Containers["app"] = append(observed.Containers["app"], observedServiceContainer("app", n, container.StateRunning, "old"))
			}
			plan, err := reconcile(t.Context(), project, observed, startScopeOptions(ScopeCreateStart), noPrompt)
			if err != nil {
				t.Fatal(err)
			}
			var created, removed []string
			var pre, post int
			for _, node := range plan.Nodes {
				switch node.Operation.Type {
				case planning.OpCreateContainer:
					created = append(created, node.Operation.ResourceID)
				case planning.OpRemoveContainer:
					removed = append(removed, node.Operation.ResourceID)
				case planning.OpRunPreStart:
					pre++
				case planning.OpRunPostStart:
					post++
				}
			}
			slices.Sort(created)
			slices.Sort(removed)
			if !slices.Equal(created, tc.created) || !slices.Equal(removed, tc.removed) || pre != tc.pre || post != tc.post {
				t.Fatalf("created %v, removed %v, pre_start %d, post_start %d\n%s", created, removed, pre, post, plan)
			}
		})
	}
}

func TestSpecFailedHookOnRetry(t *testing.T) {
	for _, tc := range []struct {
		name             string
		desired          int
		running, cleanup bool
	}{
		{"keep-running", 2, true, false},
		{"fresh-start", 2, false, true},
		{"zero-scale", 0, false, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			svc := types.ServiceConfig{Name: "app", Scale: &tc.desired, PreStart: []types.PreStartHook{{}}}
			hash, err := serviceHashWithResolvedRefs(svc, nil)
			if err != nil {
				t.Fatal(err)
			}
			obs := emptyObserved()
			stale := observedServiceContainer("old-hook", 1, container.StateExited, "old")
			obs.HookContainers = map[string][]observedContainer{"app": {stale}}
			if tc.running {
				obs.Containers["app"] = []observedContainer{observedServiceContainer("app", 1, container.StateRunning, hash)}
			}
			project := &types.Project{Name: "myproject", Services: types.Services{"app": svc}}
			plan, err := reconcile(t.Context(), project, obs, startScopeOptions(ScopeCreateStart), noPrompt)
			if err != nil {
				t.Fatal(err)
			}
			cleanup := false
			for _, n := range plan.Nodes {
				op := n.Operation
				if op.Type == planning.OpRemoveContainer && op.Container.ID == stale.ID {
					cleanup = true
					if !op.RemoveVolumes || !op.BestEffort {
						t.Fatal("expected best-effort removal with anonymous volumes")
					}
				}
				if (tc.running || tc.desired == 0) && (op.Type == planning.OpCreateHookContainer || op.Type == planning.OpRunPreStart) {
					t.Fatal("unexpected setup")
				}
			}
			if cleanup != tc.cleanup {
				t.Fatalf("cleanup=%v\n%s", cleanup, plan)
			}
		})
	}
}
