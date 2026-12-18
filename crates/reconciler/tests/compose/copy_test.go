package containerops

import (
	"github.com/docker/compose/v5/internal/engine"
	"github.com/docker/compose/v5/pkg/api"
	"github.com/moby/moby/api/types/container"
	"testing"
)

func TestSpecCopyScope(t *testing.T) {
	for _, tc := range []struct {
		name   string
		dir    copyDirection
		index  int
		want   int
		oneOff engine.OneOff
	}{
		{"read-all", fromService, 0, 1, engine.OneOffInclude},
		{"write-all", toService, 0, 3, engine.OneOffInclude},
		{"read-all-with-index", fromService, 2, 1, engine.OneOffExclude},
		{"write-all-with-index", toService, 2, 1, engine.OneOffExclude},
	} {
		t.Run(tc.name, func(t *testing.T) {
			listed := []container.Summary{webContainer("web2"), webContainer("web3"), webContainer("web1")}
			b := &fakeBackend{listed: listed}
			got, err := New(b).listContainersTargetedForCopy(t.Context(), "proj", api.CopyOptions{All: true, Index: tc.index}, tc.dir, "web")
			if err != nil || len(got) != tc.want || b.oneOff != tc.oneOff || b.index != tc.index {
				t.Fatalf("err=%v targets=%d one-off=%v index=%d", err, len(got), b.oneOff, b.index)
			}
		})
	}
}
