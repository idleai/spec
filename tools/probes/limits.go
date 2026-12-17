// Loaded by go test -overlay into the Kubernetes LimitRanger package.
package limitranger

import (
	"fmt"
	v1 "k8s.io/api/core/v1"
	"k8s.io/apimachinery/pkg/api/resource"
	utilfeature "k8s.io/apiserver/pkg/util/feature"
	gate "k8s.io/component-base/featuregate/testing"
	api "k8s.io/kubernetes/pkg/apis/core"
	"k8s.io/kubernetes/pkg/features"
	"testing"
)

func TestBlueprintOutputs(t *testing.T) {
	gate.SetFeatureGateDuringTest(t, utilfeature.DefaultFeatureGate, features.PodLevelResources, true)
	const pages = "hugepages-2Mi"
	policy := v1.LimitRange{Spec: v1.LimitRangeSpec{Limits: []v1.LimitRangeItem{{
		Type: v1.LimitTypePod, Max: v1.ResourceList{pages: resource.MustParse("4Gi")},
	}}}}
	requirements := func(size string) api.ResourceRequirements {
		quantities := api.ResourceList{pages: resource.MustParse(size), api.ResourceCPU: resource.MustParse("100m")}
		return getResourceRequirements(quantities, quantities)
	}
	for _, size := range []string{"4Gi", "8Gi"} {
		pod := validPodWithPodLevelResources("study", 1, requirements("2Gi"), requirements(size))
		err := PodValidateLimitFunc(&policy, &pod, nil)
		if size == "4Gi" {
			fmt.Printf("BLUEPRINT check-hugepage-bound.allowed %t\n", err == nil)
		}
		if size == "8Gi" && err == nil {
			t.Fatal("expected rejection of 8Gi")
		}
	}
}
