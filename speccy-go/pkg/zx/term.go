//go:build linux

package zx

import (
	"fmt"
	"os"
	"os/exec"
	"sync"
	"time"
	"unicode/utf8"
	"unsafe"
)

// TermIO renders the ZX screen into an ANSI terminal and reads the
// keyboard from raw stdin. This is the WSL2 / SSH mode: no framebuffer,
// no evdev — the environment runs in any truecolor terminal.
//
// Rendering: one terminal cell per ZX character cell (34x26 including a
// border frame). Cells whose bitmap still matches their glyph render as
// the real character (normal or inverse); anything touched by graphics
// renders as a 2x2 quadrant block approximation.
//
// Child programs (RUN) inherit the tty for output but read their input
// from a pipe: the parent keeps the single raw-mode reader on stdin and
// forwards the bytes (see RunChild), so parent and child never fight
// over the terminal.
type TermIO struct {
	scr *Screen
	in  *os.File
	out *os.File

	rawSaved [64]byte
	rawLen   int
	haveRaw  bool

	mu        sync.Mutex
	prev      []termCell
	force     bool
	suspended bool
	closed    bool

	events chan Event
	done   chan struct{} // closed on stdin EOF; guards late event sends
	matrix Matrix

	fwdMu  sync.Mutex
	fwd    *os.File // when non-nil, raw bytes go to the child instead
	bytesC chan byte
}

type termCell struct {
	r      rune
	fg, bg [3]byte
}

const (
	termCols = Cols + 2 // border frame
	termRows = Rows + 2

	ioctlTCGETS = 0x5401
	ioctlTCSETS = 0x5402
)

// NewTermIO opens terminal mode on stdin/stdout. stdout must accept
// ANSI; raw mode is applied to stdin when it is a tty (a child program
// reads a pipe that already carries raw bytes, so no tty is fine).
func NewTermIO(scr *Screen) (*TermIO, error) {
	return newTermIO(scr, os.Stdin, os.Stdout, true)
}

// NewTermIOForTest wires the terminal to arbitrary files and skips all
// termios calls.
func NewTermIOForTest(scr *Screen, in, out *os.File) *TermIO {
	t, _ := newTermIO(scr, in, out, false)
	return t
}

func newTermIO(scr *Screen, in, out *os.File, useTermios bool) (*TermIO, error) {
	t := &TermIO{
		scr:    scr,
		in:     in,
		out:    out,
		events: make(chan Event, 64),
		done:   make(chan struct{}),
		bytesC: make(chan byte, 256),
	}
	if useTermios {
		t.enterRaw() // best effort: fails silently on a pipe stdin
	}
	// Only the session that owns the real tty (raw mode succeeded)
	// switches to the alternate screen and hides the cursor. A child
	// program reading the forwarding pipe just paints cells on top of
	// the parent's picture — no screen switch, no cursor games.
	if t.haveRaw {
		t.out.WriteString("\x1b[?1049h\x1b[2J\x1b[?25l")
	}
	t.force = true
	go t.readLoop()
	go t.parseLoop()
	return t, nil
}

// StdoutIsTerminal reports whether stdout looks like an ANSI terminal.
func StdoutIsTerminal() bool {
	var buf [64]byte
	return ioctlPtr(os.Stdout.Fd(), ioctlTCGETS, unsafe.Pointer(&buf[0])) == nil
}

func stdinIsTerminal() bool {
	var buf [64]byte
	return ioctlPtr(os.Stdin.Fd(), ioctlTCGETS, unsafe.Pointer(&buf[0])) == nil
}

// enterRaw puts stdin into raw-ish mode (no echo, no line buffering,
// no signals — Ctrl+C is the BREAK key here).
func (t *TermIO) enterRaw() {
	var tio [64]byte
	if err := ioctlPtr(t.in.Fd(), ioctlTCGETS, unsafe.Pointer(&tio[0])); err != nil {
		return
	}
	t.rawSaved = tio
	t.haveRaw = true
	// struct termios (kernel): c_iflag +0, c_oflag +4, c_cflag +8,
	// c_lflag +12, c_line +16, c_cc +17 (verified against headers).
	get := func(off int) uint32 {
		return uint32(tio[off]) | uint32(tio[off+1])<<8 | uint32(tio[off+2])<<16 | uint32(tio[off+3])<<24
	}
	put := func(off int, v uint32) {
		tio[off], tio[off+1], tio[off+2], tio[off+3] = byte(v), byte(v>>8), byte(v>>16), byte(v>>24)
	}
	const (
		icrnl  = 0x100
		ixon   = 0x400
		inlcr  = 0x40
		isig   = 0x1
		icanon = 0x2
		echo   = 0x8
		iexten = 0x8000
	)
	put(0, get(0)&^uint32(icrnl|ixon|inlcr))
	put(12, get(12)&^uint32(isig|icanon|echo|iexten))
	tio[17+6] = 1 // VMIN: block for one byte
	tio[17+5] = 0 // VTIME
	ioctlPtr(t.in.Fd(), ioctlTCSETS, unsafe.Pointer(&tio[0]))
}

func (t *TermIO) restoreTermios() {
	if t.haveRaw {
		ioctlPtr(t.in.Fd(), ioctlTCSETS, unsafe.Pointer(&t.rawSaved[0]))
	}
}

// ---------- input ----------

// readLoop is the only reader of stdin. While a child runs, bytes are
// forwarded verbatim into its input pipe.
func (t *TermIO) readLoop() {
	buf := make([]byte, 128)
	for {
		n, err := t.in.Read(buf)
		if n > 0 {
			t.fwdMu.Lock()
			fwd := t.fwd
			t.fwdMu.Unlock()
			if fwd != nil {
				fwd.Write(buf[:n])
			} else {
				for _, b := range buf[:n] {
					t.bytesC <- b
				}
			}
		}
		if err != nil {
			close(t.bytesC)
			return
		}
	}
}

func (t *TermIO) nextByte(timeout time.Duration) (byte, bool) {
	if timeout <= 0 {
		b, ok := <-t.bytesC
		return b, ok
	}
	select {
	case b, ok := <-t.bytesC:
		return b, ok
	case <-time.After(timeout):
		return 0, false
	}
}

func (t *TermIO) parseLoop() {
	for {
		b, ok := t.nextByte(0)
		if !ok {
			// stdin is gone (terminal closed, piped input ended):
			// tell the shell to quit, then stop emitting.
			t.emit(KQuit, false, false)
			close(t.done)
			return
		}
		switch {
		case b == 0x1b:
			t.parseEscape()
		case b == '\r' || b == '\n':
			t.emit(KEnter, false, false)
		case b == 0x7f || b == 0x08:
			t.emit(K0, true, false) // DELETE
		case b == 0x09: // Tab = the CS+SS chord: extended mode
			t.emit(KNone, true, true)
		case b == 0x03: // Ctrl+C = BREAK, like Esc
			t.emit(KSpace, true, false)
		case b == 0x07: // Ctrl+G = graphics mode
			t.emit(K9, true, false)
		case b == 0x11: // Ctrl+Q quits, like F10
			t.emit(KQuit, false, false)
		case b == 0x0c: // Ctrl+L: repaint
			t.mu.Lock()
			t.force = true
			t.render()
			t.mu.Unlock()
		case b < 0x20:
			// other control bytes: ignore
		default:
			r := rune(b)
			if b >= 0x80 {
				r = t.readUTF8(b)
			}
			if m, ok := termCharMap[r]; ok {
				t.emit(m.key, m.cs, m.ss)
			}
		}
	}
}

func (t *TermIO) readUTF8(first byte) rune {
	n := 1
	switch {
	case first&0xE0 == 0xC0:
		n = 2
	case first&0xF0 == 0xE0:
		n = 3
	case first&0xF8 == 0xF0:
		n = 4
	}
	bytes := []byte{first}
	for len(bytes) < n {
		b, ok := t.nextByte(100 * time.Millisecond)
		if !ok {
			return utf8.RuneError
		}
		bytes = append(bytes, b)
	}
	r, _ := utf8.DecodeRune(bytes)
	return r
}

// parseEscape handles ESC sequences: arrows, Delete, F10 — or a bare
// Esc, which is BREAK.
func (t *TermIO) parseEscape() {
	b, ok := t.nextByte(80 * time.Millisecond)
	if !ok {
		t.emit(KSpace, true, false) // bare Esc = BREAK
		return
	}
	switch b {
	case '[':
		var params []byte
		for {
			c, ok := t.nextByte(80 * time.Millisecond)
			if !ok {
				return
			}
			if c >= 0x40 && c <= 0x7e {
				t.dispatchCSI(c, string(params))
				return
			}
			params = append(params, c)
		}
	case 'O': // SS3: F1..F4 — swallow one byte
		t.nextByte(80 * time.Millisecond)
	default:
		// Alt+key etc: treat as Esc, drop the extra byte.
		t.emit(KSpace, true, false)
	}
}

func (t *TermIO) dispatchCSI(final byte, params string) {
	switch final {
	case 'A':
		t.emit(K7, true, false) // up
	case 'B':
		t.emit(K6, true, false) // down
	case 'C':
		t.emit(K8, true, false) // right
	case 'D':
		t.emit(K5, true, false) // left
	case '~':
		switch params {
		case "3": // Delete
			t.emit(K0, true, false)
		case "21": // F10
			t.emit(KQuit, false, false)
		}
	}
}

// emit synthesizes a press with a short hold, so INKEY$ and the BREAK
// polling see the key in the matrix even though terminals only deliver
// characters.
func (t *TermIO) emit(key ZXKey, cs, ss bool) {
	var combo []ZXKey
	if cs {
		combo = append(combo, KCS)
	}
	if ss {
		combo = append(combo, KSS)
	}
	if key != KNone && key != KQuit {
		combo = append(combo, key)
	}
	t.matrix.press(combo)
	ev := Event{Key: key, CS: cs, SS: ss, Down: true}
	t.send(ev)
	time.AfterFunc(150*time.Millisecond, func() {
		t.matrix.release(combo)
		up := ev
		up.Down = false
		t.send(up)
	})
}

// send never blocks and never touches a dead channel: the events
// channel is deliberately never closed, and done gates late timers.
func (t *TermIO) send(ev Event) {
	select {
	case <-t.done:
		return
	default:
	}
	select {
	case t.events <- ev:
	default:
	}
}

// termCharMap: printable characters back to ZX key + modifiers.
var termCharMap = map[rune]struct {
	key    ZXKey
	cs, ss bool
}{}

func init() {
	for k, l := range keyLetters {
		termCharMap[rune(l)] = struct {
			key    ZXKey
			cs, ss bool
		}{k, false, false}
		termCharMap[rune(l-32)] = struct {
			key    ZXKey
			cs, ss bool
		}{k, true, false}
	}
	for k, d := range keyDigits {
		termCharMap[rune(d)] = struct {
			key    ZXKey
			cs, ss bool
		}{k, false, false}
	}
	termCharMap[' '] = struct {
		key    ZXKey
		cs, ss bool
	}{KSpace, false, false}
	for k, e := range ssMap {
		rs := []rune(e.Text)
		if e.Word || len(rs) != 1 {
			continue
		}
		termCharMap[rs[0]] = struct {
			key    ZXKey
			cs, ss bool
		}{k, false, true}
	}
	termCharMap['↑'] = termCharMap['^']
}

// ---------- Source facet ----------

type termSource struct{ t *TermIO }

func (s termSource) Events() <-chan Event { return s.t.events }
func (s termSource) Matrix() *Matrix      { return &s.t.matrix }
func (s termSource) Close()               {} // terminal lifetime is owned by the Display facet

// RunChild delegates to the TermIO so the shell's ChildRunner check
// succeeds on the Source facet — this is what keeps the keyboard alive
// across RUN in terminal mode.
func (s termSource) RunChild(cmd *exec.Cmd) error { return s.t.RunChild(cmd) }

var _ ChildRunner = termSource{}

// Source returns the keyboard side of the terminal.
func (t *TermIO) Source() Source { return termSource{t} }

// ---------- child handoff ----------

// RunChild runs a compiled program wired to this terminal: it keeps the
// single stdin reader in the parent and forwards raw bytes through a
// pipe, while the child writes ANSI straight to the tty.
func (t *TermIO) RunChild(cmd *exec.Cmd) error {
	r, w, err := os.Pipe()
	if err != nil {
		return err
	}
	cmd.Stdin = r
	cmd.Stdout = t.out
	cmd.Stderr = nil

	t.fwdMu.Lock()
	t.fwd = w
	t.fwdMu.Unlock()
	t.mu.Lock()
	t.suspended = true
	t.mu.Unlock()

	err = cmd.Run()

	t.fwdMu.Lock()
	t.fwd = nil
	t.fwdMu.Unlock()
	w.Close()
	r.Close()
	t.mu.Lock()
	t.suspended = false
	t.force = true // the child repainted the terminal
	t.mu.Unlock()
	return err
}

// ---------- Display facet ----------

func (t *TermIO) Present(src []byte) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.suspended || t.closed {
		return
	}
	t.render()
}

func (t *TermIO) Close() {
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.closed {
		return
	}
	t.closed = true
	if t.haveRaw {
		t.out.WriteString("\x1b[0m\x1b[?25h\x1b[?1049l")
	}
	t.restoreTermios()
}

// Info describes the terminal for `speccy doctor`.
func (t *TermIO) Info() string {
	return fmt.Sprintf("ANSI-Terminal, %dx%d Zeichen", termCols, termRows)
}

// render draws the ZX screen as terminal cells, diffing against the
// previous frame so only changes are written.
func (t *TermIO) render() {
	d := t.scr.Dump()
	flash := (time.Now().UnixMilli()/320)%2 == 1

	cells := make([]termCell, termCols*termRows)
	bc := Palette[d.Border&7]
	for i := range cells {
		cells[i] = termCell{r: ' ', fg: bc, bg: bc}
	}
	for row := 0; row < Rows; row++ {
		for col := 0; col < Cols; col++ {
			cells[(row+1)*termCols+col+1] = renderCell(d, row, col, flash)
		}
	}

	var sb []byte
	if t.force || t.prev == nil || len(t.prev) != len(cells) {
		t.prev = make([]termCell, len(cells))
		for i := range t.prev {
			t.prev[i] = termCell{r: 0}
		}
		t.force = false
	}
	var lastFg, lastBg [3]byte
	colorSet := false
	lastPos := -2
	for i, c := range cells {
		if t.prev[i] == c {
			continue
		}
		t.prev[i] = c
		row, col := i/termCols, i%termCols
		// Reposition unless the previous write left the cursor exactly
		// here. Linear adjacency is not enough: crossing a grid row
		// boundary needs an explicit move, otherwise the frame smears
		// as one long wrapped line on wide terminals.
		if i != lastPos+1 || col == 0 {
			sb = append(sb, fmt.Sprintf("\x1b[%d;%dH", row+1, col+1)...)
		}
		if !colorSet || c.fg != lastFg || c.bg != lastBg {
			sb = append(sb, fmt.Sprintf("\x1b[38;2;%d;%d;%d;48;2;%d;%d;%dm",
				c.fg[0], c.fg[1], c.fg[2], c.bg[0], c.bg[1], c.bg[2])...)
			lastFg, lastBg = c.fg, c.bg
			colorSet = true
		}
		sb = utf8.AppendRune(sb, c.r)
		lastPos = i
	}
	if len(sb) > 0 {
		t.out.Write(sb)
	}
}

// renderCell turns one ZX cell into a terminal cell: the real character
// when the bitmap still matches its glyph, a quadrant block otherwise.
func renderCell(d *ScreenDump, row, col int, flash bool) termCell {
	attr := d.Attrs[row][col]
	ink := attr & 7
	paper := (attr >> 3) & 7
	if attr&AttrBright != 0 {
		ink += 8
		paper += 8
	}
	if attr&AttrFlash != 0 && flash {
		ink, paper = paper, ink
	}
	fg, bg := Palette[ink], Palette[paper]

	var bm [8]byte
	for i := 0; i < 8; i++ {
		bm[i] = d.Bitmap[row*8+i][col]
	}
	code := d.Chars[row][col]
	if code >= 32 {
		g := Glyph(code)
		if bm == g {
			return termCell{r: RuneFromCode(code), fg: fg, bg: bg}
		}
		inv := g
		for i := range inv {
			inv[i] = ^inv[i]
		}
		if bm == inv {
			return termCell{r: RuneFromCode(code), fg: bg, bg: fg}
		}
	}
	// Graphics: approximate with a quadrant block.
	quad := func(y0, x0 int) int {
		count := 0
		for y := y0; y < y0+4; y++ {
			b := bm[y]
			for x := x0; x < x0+4; x++ {
				if b&(0x80>>x) != 0 {
					count++
				}
			}
		}
		if count >= 6 {
			return 1
		}
		return 0
	}
	bits := quad(0, 4) | quad(0, 0)<<1 | quad(4, 4)<<2 | quad(4, 0)<<3
	if bits == 0 {
		return termCell{r: ' ', fg: fg, bg: bg}
	}
	return termCell{r: BlockRune(bits), fg: fg, bg: bg}
}
