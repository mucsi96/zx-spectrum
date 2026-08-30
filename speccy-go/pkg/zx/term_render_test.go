//go:build linux

package zx

import (
	"strconv"
	"strings"
	"testing"
	"time"
	"unicode/utf8"
)

// ansiEmu replays an ANSI stream into a virtual terminal, including the
// autowrap behaviour of a real terminal. Width is deliberately different
// from the ZX grid width: if the renderer forgets a cursor move, runes
// wrap to wrong positions and the comparison below fails — exactly the
// smeared-frame bug seen on a wide WSL2 terminal.
type ansiEmu struct {
	w, h     int
	row, col int
	cells    [][]rune
}

func newAnsiEmu(w, h int) *ansiEmu {
	e := &ansiEmu{w: w, h: h}
	e.cells = make([][]rune, h)
	for i := range e.cells {
		e.cells[i] = make([]rune, w)
		for j := range e.cells[i] {
			e.cells[i][j] = ' '
		}
	}
	return e
}

func (e *ansiEmu) feed(s string) {
	for len(s) > 0 {
		if strings.HasPrefix(s, "\x1b[") {
			rest := s[2:]
			end := strings.IndexFunc(rest, func(r rune) bool { return r >= 0x40 && r <= 0x7e })
			if end < 0 {
				return
			}
			final := rest[end]
			params := rest[:end]
			s = rest[end+1:]
			switch final {
			case 'H': // CUP
				e.row, e.col = 0, 0
				parts := strings.Split(params, ";")
				if len(parts) > 0 && parts[0] != "" {
					if v, err := strconv.Atoi(parts[0]); err == nil {
						e.row = v - 1
					}
				}
				if len(parts) > 1 && parts[1] != "" {
					if v, err := strconv.Atoi(parts[1]); err == nil {
						e.col = v - 1
					}
				}
			case 'J': // clear: reset cells
				for i := range e.cells {
					for j := range e.cells[i] {
						e.cells[i][j] = ' '
					}
				}
			}
			// SGR (m), mode switches (h/l) etc: no cursor effect.
			continue
		}
		r, size := utf8.DecodeRuneInString(s)
		s = s[size:]
		if e.col >= e.w { // autowrap, like a real terminal
			e.col = 0
			e.row++
		}
		if e.row >= 0 && e.row < e.h && e.col >= 0 && e.col < e.w {
			e.cells[e.row][e.col] = r
		}
		e.col++
	}
}

func (e *ansiEmu) line(row int) string {
	if row < 0 || row >= e.h {
		return ""
	}
	return strings.TrimRight(string(e.cells[row]), " ")
}

// TestTermFullFrameGeometry replays a full-frame repaint through the
// terminal emulator and checks that every character lands in its cell —
// on a terminal that is wider than the ZX grid.
func TestTermFullFrameGeometry(t *testing.T) {
	scr := NewScreen()
	scr.ClearAll(MakeAttr(0, 7, false, false))
	p := DefaultPaint()
	putText := func(row int, s string) {
		for i, r := range s {
			code, _ := CodeFromRune(r)
			scr.PutChar(row, i, code, p, false, false)
		}
	}
	putText(0, "ZEILE NULL")
	putText(1, "ZEILE EINS")
	putText(21, "GANZ UNTEN")

	h := newTermHarness(t, scr)
	h.t.Present(nil)

	// Wait for the frame to be flushed, then replay it at 50 columns —
	// wider than the 34-column grid, narrower than two rows, so any
	// missing cursor move between grid rows would wrap runes into the
	// wrong place.
	deadline := time.Now().Add(2 * time.Second)
	var emu *ansiEmu
	for time.Now().Before(deadline) {
		emu = newAnsiEmu(50, 40)
		emu.feed(h.output())
		if strings.Contains(emu.line(22), "GANZ UNTEN") {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	// Grid row r is terminal row r+1 (border frame), col offset 1.
	if got := emu.line(1); got != " ZEILE NULL" {
		t.Errorf("Zeile 0: %q", got)
	}
	if got := emu.line(2); got != " ZEILE EINS" {
		t.Errorf("Zeile 1: %q", got)
	}
	if got := emu.line(22); got != " GANZ UNTEN" {
		t.Errorf("Zeile 21: %q", got)
	}
	// Nothing may leak beyond the grid width — the wide-terminal smear.
	for r := 0; r < 40; r++ {
		if len(emu.line(r)) > termCols {
			t.Errorf("Zeile %d laeuft ueber das Raster hinaus: %q", r, emu.line(r))
		}
	}
}

// A second frame with a small change must still position correctly.
func TestTermDiffFrameGeometry(t *testing.T) {
	scr := NewScreen()
	scr.ClearAll(MakeAttr(0, 7, false, false))
	h := newTermHarness(t, scr)
	h.t.Present(nil)
	h.waitOutput(t, "\x1b[26;1H") // last border row of the full paint

	before := len(h.output())
	p := DefaultPaint()
	code, _ := CodeFromRune('X')
	scr.PutChar(10, 5, code, p, false, false)
	h.t.Present(nil)

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if strings.Contains(h.output()[before:], "X") {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	diff := h.output()[before:]
	// The changed cell sits at grid row 10, col 5 -> terminal 12;7.
	if !strings.Contains(diff, "\x1b[12;7H") {
		t.Errorf("Diff positioniert nicht: %q", diff)
	}
}
