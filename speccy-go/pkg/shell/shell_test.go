package shell

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

func newTestShell(t *testing.T) *Shell {
	t.Helper()
	sh, err := New(Config{
		StoreDir: t.TempDir(),
		CacheDir: filepath.Join(cacheRoot(t), "shellcache"),
		Display:  &zx.HeadlessDisplay{},
		Input:    zx.NewScriptSource(16),
		ReopenInput: func() zx.Source {
			return zx.NewScriptSource(16)
		},
		ChildEnv: []string{
			"SPECCY_DISPLAY=headless",
			"SPECCY_NOINPUT=1",
			"SPECCY_MUTE=1",
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	return sh
}

func press(sh *Shell, key zx.ZXKey, cs, ss bool) {
	sh.HandleEvent(zx.Event{Key: key, CS: cs, SS: ss, Down: true})
}

var letterKeys = map[rune]zx.ZXKey{
	'a': zx.KA, 'b': zx.KB, 'c': zx.KC, 'd': zx.KD, 'e': zx.KE, 'f': zx.KF,
	'g': zx.KG, 'h': zx.KH, 'i': zx.KI, 'j': zx.KJ, 'k': zx.KK, 'l': zx.KL,
	'm': zx.KM, 'n': zx.KN, 'o': zx.KO, 'p': zx.KP, 'q': zx.KQ, 'r': zx.KR,
	's': zx.KS, 't': zx.KT, 'u': zx.KU, 'v': zx.KV, 'w': zx.KW, 'x': zx.KX,
	'y': zx.KY, 'z': zx.KZ,
}

var digitKeys = map[rune]zx.ZXKey{
	'1': zx.K1, '2': zx.K2, '3': zx.K3, '4': zx.K4, '5': zx.K5,
	'6': zx.K6, '7': zx.K7, '8': zx.K8, '9': zx.K9, '0': zx.K0,
}

var symKeys = map[rune]zx.ZXKey{
	'"': zx.KP, '=': zx.KL, '+': zx.KK, '-': zx.KJ, ';': zx.KO,
	',': zx.KN, '.': zx.KM, ':': zx.KZ, '*': zx.KB, '/': zx.KV,
	'(': zx.K8, ')': zx.K9, '<': zx.KR, '>': zx.KT,
	'!': zx.K1, '@': zx.K2, '#': zx.K3, '$': zx.K4, '%': zx.K5,
	'&': zx.K6, '\'': zx.K7, '_': zx.K0,
}

// typeText drives the shell like fingers on the rubber keys. It uses
// L-mode characters, so keywords must come from K-mode key presses.
func typeText(sh *Shell, s string) {
	for _, r := range s {
		switch {
		case r >= 'a' && r <= 'z':
			press(sh, letterKeys[r], false, false)
		case r >= 'A' && r <= 'Z':
			press(sh, letterKeys[r+32], true, false)
		case r >= '0' && r <= '9':
			press(sh, digitKeys[r], false, false)
		case r == ' ':
			press(sh, zx.KSpace, false, false)
		default:
			press(sh, symKeys[r], false, true)
		}
	}
}

func enter(sh *Shell) { press(sh, zx.KEnter, false, false) }

func TestKeywordEntry(t *testing.T) {
	sh := newTestShell(t)
	// At line start the cursor is K: pressing P gives PRINT.
	press(sh, zx.KP, false, false)
	if got := string(sh.edit); got != "PRINT " {
		t.Fatalf("edit = %q, erwartet %q", got, "PRINT ")
	}
	// After the keyword the cursor is L: p is just a letter now.
	press(sh, zx.KP, false, false)
	if got := string(sh.edit); got != "PRINT p" {
		t.Fatalf("edit = %q", got)
	}
}

func TestModeAfterThen(t *testing.T) {
	sh := newTestShell(t)
	typeText(sh, "10 ")
	if m := sh.cursorMode(); m != zx.ModeK {
		t.Fatalf("nach Zeilennummer: Modus %v, erwartet K", m)
	}
	press(sh, zx.KU, false, false) // IF
	typeText(sh, "a=1 ")
	press(sh, zx.KG, false, true) // SS+G = THEN
	if m := sh.cursorMode(); m != zx.ModeK {
		t.Fatalf("nach THEN: Modus %v, erwartet K", m)
	}
	press(sh, zx.KR, false, false) // RUN? no: K mode R = RUN
	if !strings.Contains(string(sh.edit), "THEN RUN") {
		t.Fatalf("edit = %q", string(sh.edit))
	}
}

func TestExtendedMode(t *testing.T) {
	sh := newTestShell(t)
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false) // PRINT
	// CS+SS = extended mode, then T = RND.
	sh.HandleEvent(zx.Event{Key: zx.KNone, CS: true, SS: true, Down: true})
	if sh.cursorMode() != zx.ModeE {
		t.Fatal("nicht im E-Modus")
	}
	press(sh, zx.KT, false, false)
	if !strings.Contains(string(sh.edit), "RND") {
		t.Fatalf("edit = %q", string(sh.edit))
	}
	if sh.cursorMode() == zx.ModeE {
		t.Fatal("E-Modus haette enden muessen")
	}
}

func TestStoreLineAndListing(t *testing.T) {
	sh := newTestShell(t)
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false) // PRINT
	typeText(sh, `"hallo"`)
	enter(sh)
	l := sh.store.Get(10)
	if l == nil || l.Src != `PRINT "hallo"` {
		t.Fatalf("Zeile 10: %+v", l)
	}
	row := strings.TrimRight(sh.scr.TextLine(0), " ")
	if row != `  10>PRINT "hallo"` {
		t.Fatalf("Listing: %q", row)
	}
}

func TestSyntaxFehlerFragezeichen(t *testing.T) {
	sh := newTestShell(t)
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false) // PRINT
	typeText(sh, "(")
	enter(sh)
	if sh.store.Get(10) != nil {
		t.Fatal("fehlerhafte Zeile wurde gespeichert")
	}
	if sh.errPos < 0 || sh.errMsg == "" {
		t.Fatalf("kein Fehlerzeichen: pos=%d msg=%q", sh.errPos, sh.errMsg)
	}
	// The lower screen shows the German hint.
	hint := strings.TrimRight(sh.scr.TextLine(zx.Rows-1), " ")
	if !strings.HasPrefix(hint, "? ") {
		t.Fatalf("Hinweiszeile: %q", hint)
	}
}

func TestDirektBorderUndPrint(t *testing.T) {
	sh := newTestShell(t)
	press(sh, zx.KB, false, false) // BORDER
	typeText(sh, "2")
	enter(sh)
	if sh.scr.Border() != 2 {
		t.Fatalf("Border = %d", sh.scr.Border())
	}
	press(sh, zx.KP, false, false) // PRINT
	typeText(sh, "3+4")
	enter(sh)
	if got := strings.TrimRight(sh.scr.TextLine(0), " "); got != "7" {
		t.Fatalf("PRINT 3+4: %q", got)
	}
}

func TestDirektFalscheFarbe(t *testing.T) {
	sh := newTestShell(t)
	press(sh, zx.KB, false, false) // BORDER
	typeText(sh, "9")
	enter(sh)
	if !strings.HasPrefix(sh.report, "K ") {
		t.Fatalf("report = %q", sh.report)
	}
}

func TestRunDurchDenCompiler(t *testing.T) {
	sh := newTestShell(t)
	if sh.builder.GoBin == "" {
		t.Skip("go toolchain not found")
	}
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false) // PRINT
	typeText(sh, `"es geht!"`)
	enter(sh)
	typeText(sh, "20 ")
	press(sh, zx.KP, false, false)
	typeText(sh, "6*7")
	enter(sh)
	press(sh, zx.KR, false, false) // RUN
	enter(sh)
	if got := strings.TrimRight(sh.scr.TextLine(0), " "); got != "es geht!" {
		t.Fatalf("Zeile 0: %q (report %q)", got, sh.report)
	}
	if got := strings.TrimRight(sh.scr.TextLine(1), " "); got != "42" {
		t.Fatalf("Zeile 1: %q", got)
	}
	if sh.report != "0 OK, 20:1" {
		t.Fatalf("report = %q", sh.report)
	}
}

// Variables survive between direct commands, like on the real machine:
// LET a=5 then PRINT a works even though each command is its own
// compiled program.
func TestVariablenBleiben(t *testing.T) {
	sh := newTestShell(t)
	if sh.builder.GoBin == "" {
		t.Skip("go toolchain not found")
	}
	press(sh, zx.KL, false, false) // LET
	typeText(sh, "zz=5")
	enter(sh)
	if sh.report != "0 OK, 0:1" {
		t.Fatalf("LET report: %q", sh.report)
	}
	press(sh, zx.KP, false, false) // PRINT
	typeText(sh, "zz*2")
	enter(sh)
	if got := strings.TrimRight(sh.scr.TextLine(0), " "); got != "10" {
		t.Fatalf("PRINT zz*2: %q (report %q)", got, sh.report)
	}
}

func TestSaveLoadCat(t *testing.T) {
	sh := newTestShell(t)
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false)
	typeText(sh, `"x"`)
	enter(sh)
	press(sh, zx.KS, false, false) // SAVE
	typeText(sh, `"test"`)
	enter(sh)
	if !strings.Contains(sh.report, "Gespeichert") {
		t.Fatalf("report = %q", sh.report)
	}
	press(sh, zx.KA, false, false) // NEW
	enter(sh)
	if sh.store.Len() != 0 {
		t.Fatal("NEW hat nicht geleert")
	}
	press(sh, zx.KJ, false, false) // LOAD
	typeText(sh, `"test"`)
	enter(sh)
	if sh.store.Get(10) == nil {
		t.Fatalf("LOAD fehlgeschlagen: %q", sh.report)
	}
}

func TestGraphicsModeBlocks(t *testing.T) {
	sh := newTestShell(t)
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false) // PRINT
	press(sh, zx.KP, false, true)  // quote
	press(sh, zx.K9, true, false)  // GRAPHICS
	if sh.cursorMode() != zx.ModeG {
		t.Fatal("nicht im G-Modus")
	}
	press(sh, zx.K8, false, false) // block graphic
	press(sh, zx.K9, true, false)  // leave graphics
	press(sh, zx.KP, false, true)  // quote
	enter(sh)
	l := sh.store.Get(10)
	if l == nil || !strings.ContainsRune(l.Src, '▖') {
		t.Fatalf("Blockgrafik fehlt: %+v", l)
	}
}
