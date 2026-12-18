package compose

import (
	"strings"
	"testing"

	"github.com/compose-spec/compose-go/v2/types"
	"github.com/docker/compose/v5/internal/planning"
	"github.com/moby/moby/api/types/container"
	"go.uber.org/mock/gomock"
)

// Vary an independently chosen third replica. Service health and successful
// completion have different exit rules but neither is "first success wins".
func TestSpecReplicaReadiness(t *testing.T) {
	for _, tc := range []struct {
		name          string
		last          container.ContainerState
		thirdStatus   container.HealthStatus
		strict, ready bool
		problem       string
	}{
		{"running-fallback", container.StateRunning, "", false, true, ""},
		{"strict-missing-healthcheck", container.StateRunning, "", true, false, "no healthcheck"},
		{"last-pending", container.StateCreated, "", false, false, ""},
		{"last-unhealthy", container.StateRunning, container.Unhealthy, false, false, "unhealthy"},
		{"last-exited", container.StateExited, "", false, false, "exited"},
		{"all-healthy", container.StateRunning, container.Healthy, true, true, ""},
	} {
		t.Run(tc.name, func(t *testing.T) {
			svc, client, _ := newStartPhaseTestService(t)
			replicas := Containers{{ID: "one"}, {ID: "two"}, {ID: "three"}}
			check := &container.HealthConfig{Test: []string{"CMD", "check"}}
			for _, id := range []string{"one", "two"} {
				client.EXPECT().ContainerInspect(gomock.Any(), id, gomock.Any()).Return(inspectResultOf(id, "test-"+id, container.StateRunning, 0, &container.Health{Status: container.Healthy}, check), nil)
			}
			var health *container.Health
			if tc.thirdStatus == "" {
				check = nil
			} else {
				health = &container.Health{Status: tc.thirdStatus}
			}
			client.EXPECT().ContainerInspect(gomock.Any(), "three", gomock.Any()).Return(inspectResultOf("three", "test-three", tc.last, 0, health, check), nil)
			ready, err := svc.isServiceHealthy(t.Context(), replicas, !tc.strict)
			if ready != tc.ready || (tc.problem == "") != (err == nil) || err != nil && !strings.Contains(err.Error(), tc.problem) {
				t.Fatalf("ready=%v err=%v", ready, err)
			}
		})
	}
}

func TestSpecJobReplicas(t *testing.T) {
	for _, tc := range []struct {
		name       string
		state      container.ContainerState
		exit       int
		done, fail bool
	}{
		{"one-pending", container.StateRunning, 0, false, false},
		{"one-failed", container.StateExited, 7, false, true},
		{"all-success", container.StateExited, 0, true, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			svc, client, _ := newStartPhaseTestService(t)
			replicas := Containers{}
			for _, id := range []string{"one", "two", "three"} {
				state, code := container.StateExited, 0
				if id == "three" {
					state, code = tc.state, tc.exit
				}
				replicas = append(replicas, container.Summary{ID: id, Names: []string{"/test-" + id}})
				client.EXPECT().ContainerInspect(gomock.Any(), id, gomock.Any()).Return(inspectResultOf(id, "test-"+id, state, code, nil, nil), nil)
			}
			done, err := svc.checkDependencyCompleted(t.Context(), "migration", types.ServiceDependency{Required: true}, replicas)
			if done != tc.done || (err != nil) != tc.fail {
				t.Fatalf("completed=%v err=%v", done, err)
			}
		})
	}
}

// Web can tolerate a failed database health check. Does that still hold
// when a second service in the same startup requires the database?
func TestSpecSharedReadiness(t *testing.T) {
	for _, tc := range []struct {
		name, condition          string
		required, optionalHealth bool
	}{
		{"both-optional", types.ServiceConditionHealthy, false, true},
		{"required-health", types.ServiceConditionHealthy, true, false},
		{"required-completion", types.ServiceConditionCompletedSuccessfully, true, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			project := &types.Project{Name: "test", Services: types.Services{
				"db":     {Name: "db"},
				"web":    serviceWithDeps("web", types.DependsOnConfig{"db": {Condition: types.ServiceConditionHealthy, Required: false}}),
				"worker": serviceWithDeps("worker", types.DependsOnConfig{"db": {Condition: tc.condition, Required: tc.required}}),
			}}
			plan, err := reconcile(t.Context(), project, emptyObserved(), startScopeOptions(ScopeCreateStart), noPrompt)
			if err != nil {
				t.Fatal(err)
			}
			health := 0
			for _, n := range plan.Nodes {
				op := n.Operation
				if op.Type == planning.OpWaitCondition && op.Condition == types.ServiceConditionHealthy {
					health++
					if op.BestEffort != tc.optionalHealth {
						t.Fatalf("optional health = %t", op.BestEffort)
					}
				}
			}
			if health != 1 {
				t.Fatalf("expected one shared health check, got %d", health)
			}
		})
	}
}
