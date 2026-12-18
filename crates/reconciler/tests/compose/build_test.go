package build

import (
	"slices"
	"testing"

	"github.com/compose-spec/compose-go/v2/types"
)

// An initially disabled builder can itself require another disabled builder.
func TestSpecBuildContexts(t *testing.T) {
	service := func(name, context string) types.ServiceConfig {
		return types.ServiceConfig{Name: name, WorkloadSpec: types.WorkloadSpec{
			Build: &types.BuildConfig{AdditionalContexts: map[string]string{"base": context}},
		}}
	}
	for _, tc := range []struct {
		name, context string
		want          []string
	}{
		{"disabled-chain", "service:compiler", []string{"app", "compiler", "runtime"}},
		{"external", "docker-image://compiler", []string{"app"}},
		{"shared-context", "service:runtime", []string{"app", "runtime"}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			app := service("app", tc.context)
			app.DependsOn = types.DependsOnConfig{"db": {Condition: types.ServiceConditionStarted, Required: true}}
			p := &types.Project{Name: "demo",
				Services: types.Services{"app": app, "db": {Name: "db"}},
				DisabledServices: types.Services{
					"compiler": service("compiler", "service:runtime"),
					"runtime":  service("runtime", "./assets"),
					"other":    service("other", "service:runtime"),
				}}
			got := addBuildDependencies([]string{"app"}, p)
			slices.Sort(got)
			if !slices.Equal(got, tc.want) {
				t.Fatalf("selected %v, want %v", got, tc.want)
			}
			enabled, err := p.WithServicesEnabled(got...)
			if err != nil {
				t.Fatal(err)
			}
			for _, name := range tc.want {
				if _, ok := enabled.Services[name]; !ok {
					t.Fatalf("%s still disabled", name)
				}
			}
		})
	}
}
