// Loaded by go test -overlay into the pinned Compose CLI package.
package compose

import (
	"strings"
	"testing"
)

func TestBlueprintOutputs(t *testing.T) {
	for _, timeout := range []int{-1, 0, 1} {
		err := validateFlags(&upOptions{waitTimeout: timeout}, &createOptions{})
		if (err != nil) != (timeout < 0) {
			t.Fatalf("unexpected validation result for --wait-timeout %d: %v", timeout, err)
		}
	}
	for timeout, first := range map[int]string{-1: "--wait-timeout must", 0: "--wait cannot"} {
		up := upOptions{waitTimeout: timeout, wait: true, attach: []string{"web"}}
		create := createOptions{forceRecreate: true, noRecreate: true}
		if err := validateFlags(&up, &create); err == nil || !strings.HasPrefix(err.Error(), first) {
			t.Fatalf("timeout %d: wanted %q first, got %v", timeout, first, err)
		}
	}
}
