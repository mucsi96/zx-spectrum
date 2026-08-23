package shell

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/gogen"
)

// TestExamples makes sure every shipped example parses, transpiles,
// compiles and (where it needs no player) runs to a clean report.
func TestExamples(t *testing.T) {
	dir := filepath.Join("..", "..", "examples")
	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	if len(entries) == 0 {
		t.Fatal("keine Beispiele")
	}
	os.Setenv("SPECCY_TURBO", "1")
	defer os.Unsetenv("SPECCY_TURBO")
	for _, e := range entries {
		if !strings.HasSuffix(e.Name(), ".bas") {
			continue
		}
		t.Run(e.Name(), func(t *testing.T) {
			data, err := os.ReadFile(filepath.Join(dir, e.Name()))
			if err != nil {
				t.Fatal(err)
			}
			var input []string
			switch e.Name() {
			case "zahlenraten.bas":
				// Cannot guess a random number in a script; the
				// scripted lines run out and the run ends with
				// report 8 — parsing/compiling is still covered.
				input = []string{"50", "nein"}
			}
			r := runBasic(t, string(data), gogen.Options{}, input)
			if e.Name() == "zahlenraten.bas" {
				return
			}
			if !strings.HasPrefix(r.report, "0 ") && !strings.HasPrefix(r.report, "9 ") {
				t.Errorf("report: %q", r.report)
			}
		})
	}
}
