// Loaded by go test -overlay into the pinned Compose CLI package.
package compose

import "testing"

func TestBlueprintOutputs(t *testing.T) {
	for _, timeout := range []int{-1, 0, 1} {
		err := validateFlags(&upOptions{waitTimeout: timeout}, &createOptions{})
		if (err != nil) != (timeout < 0) {
			t.Fatalf("unexpected validation result for --wait-timeout %d: %v", timeout, err)
		}
	}
}
