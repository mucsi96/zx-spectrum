//go:build linux

package shell

import (
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// TestTerminalModeEndToEnd drives a full session the way WSL2 or SSH
// would see it: raw bytes into a TermIO, ANSI out, and a real RUN whose
// child renders through the same terminal via the forwarding pipe.
// While the shell goroutine runs, progress is observed only through the
// terminal output; shell state is checked after the goroutine exits.
func TestTerminalModeEndToEnd(t *testing.T) {
	inR, inW, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	outR, outW, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	var outMu sync.Mutex
	var out strings.Builder
	go func() {
		buf := make([]byte, 8192)
		for {
			n, err := outR.Read(buf)
			if n > 0 {
				outMu.Lock()
				out.Write(buf[:n])
				outMu.Unlock()
			}
			if err != nil {
				return
			}
		}
	}()
	waitOutput := func(what, want string) {
		t.Helper()
		deadline := time.Now().Add(30 * time.Second)
		for time.Now().Before(deadline) {
			outMu.Lock()
			s := out.String()
			outMu.Unlock()
			if strings.Contains(s, want) {
				return
			}
			time.Sleep(20 * time.Millisecond)
		}
		t.Fatalf("Timeout: %s (Ausgabe ohne %q)", what, want)
	}

	scr := zx.NewScreen()
	tio := zx.NewTermIOForTest(scr, inR, outW)
	sh, err := New(Config{
		StoreDir: t.TempDir(),
		CacheDir: filepath.Join(cacheRoot(t), "termcache"),
		Screen:   scr,
		Display:  tio,
		Input:    tio.Source(),
		ChildEnv: []string{
			"SPECCY_DISPLAY=term",
			"SPECCY_MUTE=1",
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	if sh.builder.GoBin == "" {
		t.Skip("go toolchain not found")
	}

	doneRun := make(chan struct{})
	go func() {
		sh.Run()
		close(doneRun)
	}()

	// Type a program: "10 p" gives 10 PRINT (K mode), then a string.
	// The auto-listing render proves the line was stored.
	inW.WriteString(`10 p"hallo terminal"` + "\r")
	waitOutput("Zeile 10 im Listing", "PRINT")
	waitOutput("String im Listing", "hallo terminal")

	// RUN compiles and runs the child through the terminal; the report
	// is painted into the lower screen when it finishes.
	inW.WriteString("r\r")
	waitOutput("RUN-Report", "0 OK,")

	// Ctrl+Q leaves the shell; afterwards its state is safe to read.
	inW.WriteString("\x11")
	select {
	case <-doneRun:
	case <-time.After(5 * time.Second):
		t.Fatal("Ctrl+Q beendet die Shell nicht")
	}
	if l := sh.store.Get(10); l == nil || l.Src != `PRINT "hallo terminal"` {
		t.Fatalf("Zeile 10: %+v", l)
	}
	// The report was seen in the output above; by now the quit keypress
	// has cleared it (any key clears the report line, like the original).
	if got := strings.TrimRight(sh.scr.TextLine(0), " "); got != "hallo terminal" {
		t.Fatalf("Bildschirm: %q", got)
	}
}
