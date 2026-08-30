//go:build linux

package zx

import (
	"encoding/binary"
	"os"
	"testing"
	"time"
	"unsafe"
)

// synthetic input_event bytes, matching the running kernel's ABI size.
func inputEvent(typ, code uint16, value int32) []byte {
	size := 16
	if unsafe.Sizeof(uintptr(0)) == 8 {
		size = 24
	}
	b := make([]byte, size)
	binary.LittleEndian.PutUint16(b[size-8:], typ)
	binary.LittleEndian.PutUint16(b[size-6:], code)
	binary.LittleEndian.PutUint32(b[size-4:], uint32(value))
	return b
}

func waitEvent(t *testing.T, ch <-chan Event) Event {
	t.Helper()
	select {
	case ev := <-ch:
		return ev
	case <-time.After(2 * time.Second):
		t.Fatal("kein Event")
		return Event{}
	}
}

// The evdev reader is fed through a pipe, proving the byte-level event
// parsing and the matrix bookkeeping without a real keyboard.
func TestEvdevReaderParsing(t *testing.T) {
	r, w, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	s := &EvdevSource{ch: make(chan Event, 16)}
	s.wg.Add(1)
	go s.reader(r)
	defer func() {
		w.Close()
		s.wg.Wait()
	}()

	// Shift down, P down -> capital-P event with CS set.
	w.Write(inputEvent(1, 42, 1)) // KEY_LEFTSHIFT press
	ev := waitEvent(t, s.ch)
	if ev.Key != KNone || !ev.Down {
		t.Fatalf("Shift: %+v", ev)
	}
	w.Write(inputEvent(1, 25, 1)) // KEY_P press
	ev = waitEvent(t, s.ch)
	if ev.Key != KP || !ev.CS || ev.SS || !ev.Down {
		t.Fatalf("Shift+P: %+v", ev)
	}
	if !s.matrix.Down(KP) || !s.matrix.Down(KCS) {
		t.Fatal("Matrix haelt die Tasten nicht")
	}

	// Autorepeat emits another down without changing the matrix.
	w.Write(inputEvent(1, 25, 2))
	ev = waitEvent(t, s.ch)
	if ev.Key != KP || !ev.Down {
		t.Fatalf("Repeat: %+v", ev)
	}

	// Releases clear the matrix.
	w.Write(inputEvent(1, 25, 0))
	waitEvent(t, s.ch)
	w.Write(inputEvent(1, 42, 0))
	waitEvent(t, s.ch)
	if s.matrix.Down(KP) || s.matrix.Down(KCS) {
		t.Fatal("Matrix nicht geleert")
	}

	// A host arrow key arrives as the ZX chord CS+7.
	w.Write(inputEvent(1, 103, 1)) // KEY_UP
	ev = waitEvent(t, s.ch)
	if ev.Key != K7 || !ev.CS {
		t.Fatalf("Pfeil hoch: %+v", ev)
	}
	if Inkey(&s.matrix) != "\x0b" {
		t.Fatalf("INKEY$ Pfeil hoch: %q", Inkey(&s.matrix))
	}
	w.Write(inputEvent(1, 103, 0))
	waitEvent(t, s.ch)

	// Non-key events (EV_SYN etc.) are ignored.
	w.Write(inputEvent(0, 0, 0))
	w.Write(inputEvent(1, 30, 1)) // KEY_A
	ev = waitEvent(t, s.ch)
	if ev.Key != KA {
		t.Fatalf("nach EV_SYN: %+v", ev)
	}
}
