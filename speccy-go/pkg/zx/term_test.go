//go:build linux

package zx

import (
	"os"
	"os/exec"
	"strings"
	"sync"
	"testing"
	"time"
)

// termHarness wires a TermIO to pipes and keeps draining its output.
type termHarness struct {
	t      *TermIO
	inW    *os.File
	outMu  sync.Mutex
	outBuf strings.Builder
}

func newTermHarness(tb testing.TB, scr *Screen) *termHarness {
	inR, inW, err := os.Pipe()
	if err != nil {
		tb.Fatal(err)
	}
	outR, outW, err := os.Pipe()
	if err != nil {
		tb.Fatal(err)
	}
	h := &termHarness{inW: inW}
	h.t = NewTermIOForTest(scr, inR, outW)
	go func() {
		buf := make([]byte, 4096)
		for {
			n, err := outR.Read(buf)
			if n > 0 {
				h.outMu.Lock()
				h.outBuf.Write(buf[:n])
				h.outMu.Unlock()
			}
			if err != nil {
				return
			}
		}
	}()
	tb.Cleanup(func() {
		inW.Close()
	})
	return h
}

func (h *termHarness) output() string {
	h.outMu.Lock()
	defer h.outMu.Unlock()
	return h.outBuf.String()
}

func (h *termHarness) waitOutput(tb testing.TB, want string) {
	tb.Helper()
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if strings.Contains(h.output(), want) {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	tb.Fatalf("Ausgabe enthaelt nicht %q:\n%q", want, h.output())
}

func TestTermRender(t *testing.T) {
	scr := NewScreen()
	scr.ClearAll(MakeAttr(0, 7, false, false))
	h := newTermHarness(t, scr)

	// A red 'A' at 0,0 renders as the character with truecolor ink.
	scr.PutChar(0, 0, 'A', Paint{Ink: 2, Paper: 7, Bright: 8, Flash: 8}, false, false)
	h.t.Present(nil)
	h.waitOutput(t, "\x1b[38;2;215;0;0;48;2;215;215;215mA")

	// An inverse character swaps ink and paper.
	scr.PutChar(1, 0, 'K', Paint{Ink: 0, Paper: 7, Bright: 8, Flash: 8}, false, true)
	h.t.Present(nil)
	h.waitOutput(t, "\x1b[38;2;215;215;215;48;2;0;0;0mK")

	// Graphics turn into quadrant blocks: fill the top-left quadrant
	// of a cell (4x4 pixels) far from the characters above.
	for y := 80; y < 84; y++ {
		for x := 80; x < 84; x++ {
			scr.Plot(x, y, Paint{Ink: 0, Paper: 7, Bright: 8, Flash: 8}, false, false)
		}
	}
	h.t.Present(nil)
	h.waitOutput(t, "▘")
}

func TestTermInput(t *testing.T) {
	scr := NewScreen()
	h := newTermHarness(t, scr)
	events := h.t.Source().Events()

	next := func() Event {
		t.Helper()
		deadline := time.After(2 * time.Second)
		for {
			select {
			case ev := <-events:
				if ev.Down {
					return ev
				}
			case <-deadline:
				t.Fatal("kein Event")
			}
		}
	}

	h.inW.WriteString("p")
	if ev := next(); ev.Key != KP || ev.CS || ev.SS {
		t.Fatalf("p: %+v", ev)
	}
	h.inW.WriteString("P")
	if ev := next(); ev.Key != KP || !ev.CS {
		t.Fatalf("P: %+v", ev)
	}
	h.inW.WriteString("\"")
	if ev := next(); ev.Key != KP || !ev.SS {
		t.Fatalf("Anfuehrungszeichen: %+v", ev)
	}
	h.inW.WriteString("7")
	if ev := next(); ev.Key != K7 || ev.CS {
		t.Fatalf("7: %+v", ev)
	}
	h.inW.WriteString("\x1b[A") // arrow up = CS+7
	if ev := next(); ev.Key != K7 || !ev.CS {
		t.Fatalf("Pfeil hoch: %+v", ev)
	}
	h.inW.WriteString("\r")
	if ev := next(); ev.Key != KEnter {
		t.Fatalf("Enter: %+v", ev)
	}
	h.inW.WriteString("\x7f")
	if ev := next(); ev.Key != K0 || !ev.CS {
		t.Fatalf("Backspace: %+v", ev)
	}
	h.inW.WriteString("\t") // Tab = extended mode chord
	if ev := next(); ev.Key != KNone || !ev.CS || !ev.SS {
		t.Fatalf("Tab: %+v", ev)
	}
	h.inW.WriteString("£") // UTF-8, maps to SS+X
	if ev := next(); ev.Key != KX || !ev.SS {
		t.Fatalf("Pfund: %+v", ev)
	}
	// Bare Esc needs the timeout path; it is BREAK (CS+Space).
	h.inW.WriteString("\x1b")
	if ev := next(); ev.Key != KSpace || !ev.CS {
		t.Fatalf("Esc: %+v", ev)
	}
	h.inW.WriteString("\x11") // Ctrl+Q = quit
	if ev := next(); ev.Key != KQuit {
		t.Fatalf("Ctrl+Q: %+v", ev)
	}
}

// RunChild must forward stdin bytes to the child instead of parsing them.
func TestTermRunChildForwarding(t *testing.T) {
	scr := NewScreen()
	h := newTermHarness(t, scr)

	done := make(chan error, 1)
	go func() {
		// head -c 3 exits as soon as three bytes arrived through the pipe.
		done <- h.t.RunChild(exec.Command("head", "-c", "3"))
	}()
	time.Sleep(50 * time.Millisecond) // let RunChild install the forward
	h.inW.WriteString("abc")
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("RunChild: %v", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("Weiterleitung an das Kind funktioniert nicht")
	}
	// The forwarded bytes must not have become events.
	select {
	case ev := <-h.t.Source().Events():
		t.Fatalf("unerwartetes Event: %+v", ev)
	case <-time.After(100 * time.Millisecond):
	}
}
