// Loaded by go test -overlay into the pinned Compose package.
package compose

import (
	"fmt"
	"github.com/docker/compose/v5/pkg/api"
	"github.com/moby/moby/api/types/container"
	"github.com/moby/moby/api/types/events"
	"go.uber.org/mock/gomock"
	"testing"
)

func TestBlueprintOutputs(t *testing.T) {
	svc, engine, _ := newStartPhaseTestService(t)
	engine.EXPECT().ContainerInspect(gomock.Any(), "task", gomock.Any()).Return(
		inspectResultOf("task", "migration", container.StateExited, 0, nil, nil), nil)
	done, status, err := svc.isServiceCompleted(t.Context(), Containers{{ID: "task", Names: []string{"/migration"}, Labels: map[string]string{api.ServiceLabel: "migration"}}})
	if err != nil || !done {
		t.Fatalf("migration did not finish: %v", err)
	}
	fmt.Printf("BLUEPRINT finish-migration.result %d\n", status)

	// The service has already exited by the time event observation starts.
	m, mock, _ := monitorWithEventLog(t, []container.Summary{{ID: "fast", Labels: map[string]string{api.ServiceLabel: "tests"}}}, func(log *fakeEventLog) {
		log.emit(containerMessage(events.ActionStart, "fast", "tests-1", "tests", nil))
		log.emit(containerMessage(events.ActionDie, "fast", "tests-1", "tests", map[string]string{"exitCode": "42"}))
	})
	got := recordEvents(m)
	mock.EXPECT().ContainerInspect(gomock.Any(), "fast", gomock.Any()).Return(inspectResult(false, false), nil)
	startWithin(t, m)
	if len(*got) != 2 || (*got)[1].eventType != api.ContainerEventExited {
		t.Fatalf("unexpected events %v", *got)
	}
	code := (*got)[1].exitCode
	fmt.Printf("BLUEPRINT return-test-status.fast %d\n", code)
	u := &upSession{}
	u.options.Start.ExitCodeFrom = "tests"
	capture := u.captureExitCodeFrom()
	capture(api.ContainerEvent{Type: api.ContainerEventExited, Service: "db", ExitCode: 1})
	capture(api.ContainerEvent{Type: api.ContainerEventExited, Service: "tests", ExitCode: code})
	fmt.Printf("BLUEPRINT return-test-status.run-test-stack %d\n", u.exitCode)
	capture(api.ContainerEvent{Type: api.ContainerEventExited, Service: "tests", ExitCode: 0})
	fmt.Printf("BLUEPRINT prefer-selected-exit.exit %d\n", u.exitCode)
}
