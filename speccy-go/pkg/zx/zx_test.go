package zx

import "testing"

func TestKeywordResolve(t *testing.T) {
	// K mode: one press, one keyword.
	act := Resolve(Event{Key: KP, Down: true}, ModeK)
	if act.Type != ActText || act.Text != "PRINT" || !act.Word {
		t.Fatalf("K+P: %+v", act)
	}
	act = Resolve(Event{Key: KG, Down: true}, ModeK)
	if act.Text != "GO TO" {
		t.Fatalf("K+G: %+v", act)
	}
	// Symbol shift beats K mode.
	act = Resolve(Event{Key: KP, SS: true, Down: true}, ModeK)
	if act.Text != "\"" {
		t.Fatalf("SS+P: %+v", act)
	}
	// L mode letters, caps shift for capitals.
	act = Resolve(Event{Key: KH, Down: true}, ModeL)
	if act.Text != "h" {
		t.Fatalf("L+H: %+v", act)
	}
	act = Resolve(Event{Key: KH, CS: true, Down: true}, ModeL)
	if act.Text != "H" {
		t.Fatalf("CS+H: %+v", act)
	}
	// E mode: green words plain, red words with SS.
	act = Resolve(Event{Key: KT, Down: true}, ModeE)
	if act.Text != "RND" {
		t.Fatalf("E+T: %+v", act)
	}
	act = Resolve(Event{Key: KH, SS: true, Down: true}, ModeE)
	if act.Text != "CIRCLE" {
		t.Fatalf("E+SS+H: %+v", act)
	}
	// Cursor chords.
	act = Resolve(Event{Key: K5, CS: true, Down: true}, ModeL)
	if act.Type != ActLeft {
		t.Fatalf("CS+5: %+v", act)
	}
	act = Resolve(Event{Key: K0, CS: true, Down: true}, ModeL)
	if act.Type != ActDelete {
		t.Fatalf("CS+0: %+v", act)
	}
	// BREAK.
	act = Resolve(Event{Key: KSpace, CS: true, Down: true}, ModeL)
	if act.Type != ActBreak {
		t.Fatalf("CS+Space: %+v", act)
	}
}

func TestInkey(t *testing.T) {
	var m Matrix
	if Inkey(&m) != "" {
		t.Fatal("leer erwartet")
	}
	m.press([]ZXKey{KA})
	if Inkey(&m) != "a" {
		t.Fatalf("a erwartet: %q", Inkey(&m))
	}
	m.press([]ZXKey{KCS})
	if Inkey(&m) != "A" {
		t.Fatalf("A erwartet: %q", Inkey(&m))
	}
	m.Reset()
	m.press([]ZXKey{KCS, K7})
	if Inkey(&m) != "\x0b" {
		t.Fatalf("Pfeil hoch erwartet: %q", Inkey(&m))
	}
}

func TestScreenPrintAndScroll(t *testing.T) {
	s := NewScreen()
	p := DefaultPaint()
	for i, r := range "HALLO" {
		code, _ := CodeFromRune(r)
		s.PutChar(0, i, code, p, false, false)
	}
	if got := s.TextLine(0)[:5]; got != "HALLO" {
		t.Fatalf("TextLine: %q", got)
	}
	s.ScrollUp(MakeAttr(0, 7, false, false))
	if got := s.TextLine(0)[:5]; got == "HALLO" {
		t.Fatal("Scroll hat nicht verschoben")
	}
}

func TestBlockRunesRoundtrip(t *testing.T) {
	for bits := 1; bits < 16; bits++ {
		r := BlockRune(bits)
		code, ok := CodeFromRune(r)
		if !ok || code != byte(CodeBlockFirst+bits) {
			t.Fatalf("bits %d: rune %q code %d ok %v", bits, r, code, ok)
		}
	}
	// The glyph of the full block is solid.
	g := Glyph(byte(CodeBlockFirst + 15))
	for _, row := range g {
		if row != 0xFF {
			t.Fatalf("Vollblock nicht voll: %v", g)
		}
	}
}

func TestFormatNum(t *testing.T) {
	cases := map[float64]string{
		5:     "5",
		-3:    "-3",
		0.5:   "0.5",
		3.25:  "3.25",
		1e10:  "1E+10",
		1e-10: "1E-10",
	}
	for f, want := range cases {
		if got := FormatNum(f); got != want {
			t.Errorf("FormatNum(%v) = %q, erwartet %q", f, got, want)
		}
	}
	if got := FormatNum(1.0 / 3.0); got != "0.33333333" {
		t.Errorf("1/3 = %q", got)
	}
}
