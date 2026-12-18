package compose

import (
	"reflect"
	"sort"
	"strings"
	"testing"

	"github.com/compose-spec/compose-go/v2/types"
	"github.com/docker/compose/v5/internal/planning"
	"github.com/moby/moby/api/types/container"
)

// Independent examples. Record affected services and required ordering,
// allowing arbitrary order between siblings.
func TestSpecTargetSelection(t *testing.T) {
	for _, tc := range []struct {
		name     string
		options  ReconcileOptions
		affected []string
		waitsFor map[string][]string
		remove   bool
	}{
		{"stop-middle", stopScopeOptions("api"), []string{"api"}, nil, false},
		{"stop-across-gap", stopScopeOptions("db", "web"), []string{"db", "web"}, map[string][]string{"db": {"web"}}, false},
		{"down-middle", downScopeOptions("api"), []string{"api", "web", "worker"}, map[string][]string{"api": {"web", "worker"}}, true},
		{"down-root", downScopeOptions("db"), []string{"api", "db", "web", "worker"}, map[string][]string{"db": {"api", "web", "worker"}, "api": {"web", "worker"}}, true},
		{"down-leaf", downScopeOptions("web"), []string{"web"}, nil, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			project := &types.Project{Name: "myproject", Services: types.Services{
				"db":     {Name: "db"},
				"api":    startedDependency("api", "db"),
				"web":    startedDependency("web", "api"),
				"worker": startedDependency("worker", "api"),
				"cache":  {Name: "cache"},
			}}
			plan, err := reconcile(t.Context(), project, observedRunning("db", "api", "web", "worker", "cache"), tc.options, noPrompt)
			if err != nil {
				t.Fatal(err)
			}
			var stopped, removed []string
			stops := map[string]*planning.PlanNode{}
			for _, n := range plan.Nodes {
				name := strings.Split(n.Operation.ResourceID, ":")[1]
				switch n.Operation.Type {
				case planning.OpStopContainer:
					stopped = append(stopped, name)
					stops[name] = n
				case planning.OpRemoveContainer:
					removed = append(removed, name)
				}
			}
			sort.Strings(stopped)
			sort.Strings(removed)
			if !reflect.DeepEqual(stopped, tc.affected) {
				t.Fatalf("stopped %v", stopped)
			}
			if tc.remove && !reflect.DeepEqual(removed, tc.affected) || !tc.remove && len(removed) > 0 {
				t.Fatalf("removed %v", removed)
			}
			required := planning.OpStopContainer
			if tc.remove {
				required = planning.OpRemoveContainer
			}
			var waits func(*planning.PlanNode, string) bool
			waits = func(n *planning.PlanNode, service string) bool {
				for _, d := range n.DependsOn {
					if d.Operation.ResourceID == "service:"+service+":1" && d.Operation.Type == required || waits(d, service) {
						return true
					}
				}
				return false
			}
			for service, others := range tc.waitsFor {
				for _, other := range others {
					if !waits(stops[service], other) {
						t.Fatalf("%s can stop early, before %s finishes", service, other)
					}
				}
			}
		})
	}
}

func TestSpecTeardownAllReplicas(t *testing.T) {
	for _, tc := range []struct {
		name   string
		opts   ReconcileOptions
		remove bool
	}{
		{"stop", stopScopeOptions("db", "api"), false},
		{"down", downScopeOptions("db"), true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			project := &types.Project{Name: "myproject", Services: types.Services{"db": {Name: "db"}, "api": startedDependency("api", "db")}}
			obs := observedRunning("api", "db")
			obs.Containers["api"] = append(obs.Containers["api"], observedServiceContainer("api", 3, container.StateRunning, "hash"))
			plan, err := reconcile(t.Context(), project, obs, tc.opts, noPrompt)
			if err != nil {
				t.Fatal(err)
			}
			var deps []string
			for _, n := range plan.Nodes {
				if n.Operation.Type != planning.OpStopContainer || n.Operation.ResourceID != "service:db:1" {
					continue
				}
				for _, dep := range n.DependsOn {
					if tc.remove && dep.Operation.Type == planning.OpRemoveContainer || !tc.remove && dep.Operation.Type == planning.OpStopContainer {
						deps = append(deps, dep.Operation.ResourceID)
					}
				}
			}
			sort.Strings(deps)
			if !reflect.DeepEqual(deps, []string{"service:api:1", "service:api:3"}) {
				t.Fatalf("database waited on %v\n%s", deps, plan)
			}
		})
	}
}
