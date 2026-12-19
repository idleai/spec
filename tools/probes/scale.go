// Loaded by go test -overlay into the pinned kubectl scale package.
package scale

import (
	"context"
	"testing"

	autoscaling "k8s.io/api/autoscaling/v1"
	"k8s.io/apimachinery/pkg/runtime"
	"k8s.io/client-go/scale/fake"
	client "k8s.io/client-go/testing"
)

func TestBlueprintOutputs(t *testing.T) {
	const requested = 3
	for _, sample := range []struct {
		desired, reported int32
		done              bool
	}{{3, 2, false}, {3, 3, true}, {4, 2, true}} {
		scales := &fake.FakeScaleClient{}
		scales.AddReactor("get", "deployments", func(client.Action) (bool, runtime.Object, error) {
			return true, &autoscaling.Scale{
				Spec:   autoscaling.ScaleSpec{Replicas: sample.desired},
				Status: autoscaling.ScaleStatus{Replicas: sample.reported},
			}, nil
		})
		poll := scaleHasDesiredReplicas(scales, deploygvr.GroupResource(), "app", "default", requested)
		if done, err := poll(context.Background()); err != nil || done != sample.done {
			t.Fatalf("poll for %+v returned %v, %v", sample, done, err)
		}
	}
}
