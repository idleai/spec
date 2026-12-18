// Loaded by go test -overlay into the Kubernetes Job controller.
package job

import (
	"fmt"
	clocktesting "k8s.io/utils/clock/testing"
	"testing"
	"time"
)

func TestBlueprintOutputs(t *testing.T) {
	failed := time.Unix(0, 0)
	for k, elapsed := range map[string]time.Duration{"remaining-delay": 15 * time.Second, "later": 41 * time.Second} {
		clock := clocktesting.NewFakeClock(failed.Add(elapsed))
		remaining := getRemainingTimeForFailuresCount(clock, 10*time.Second, 60*time.Second, 3, &failed)
		fmt.Printf("BLUEPRINT delay-retry.%s %d\n", k, remaining/time.Second)
	}
}
