package basic

import (
	"strings"
	"testing"
)

func mustParse(t *testing.T, src string) []Stmt {
	t.Helper()
	stmts, err := ParseStmts(src, false)
	if err != nil {
		t.Fatalf("ParseStmts(%q): %v", src, err)
	}
	return stmts
}

func TestParseRepoPrograms(t *testing.T) {
	// The lines from the existing programs/ folder must all parse.
	lines := []string{
		`PRINT "Wie lautet die erste Zahl"`,
		`INPUT X`,
		`LET Q=X+Y`,
		`LET N=INT(RND*100)`,
		`IF G>N THEN GO TO 110`,
		`IF Q$="ja" THEN GO TO 10`,
		`PRINT "Zu gross! Bitte nochmal raten!"`,
		`STOP`,
		`IF C<10 THEN GO TO 20`,
		`FOR Z=1 TO 10 STEP 1`,
		`NEXT Z`,
	}
	for _, l := range lines {
		mustParse(t, l)
	}
}

func TestParseVariants(t *testing.T) {
	for _, src := range []string{
		`PRINT AT 10,5; INK 2; "hi"; TAB 20; 42`,
		`PLOT INK 3; 100,80`,
		`DRAW 50,50,PI`,
		`CIRCLE 128,88,40`,
		`BEEP .5,12`,
		`DIM a(10,10)`,
		`DIM n$(5)`,
		`READ a,b$: DATA 1,-2,"x"`,
		`RESTORE 100`,
		`LET a$="hallo"`,
		`LET b$=a$(2 TO 3)+CHR$ 65`,
		`LET a$(2 TO 3)="xy"`,
		`IF NOT a=1 AND b<2 OR c THEN PRINT "ja": GO SUB 100`,
		`PAUSE 0`,
		`POKE 5,5`, // must NOT parse (unsupported)
	} {
		_, err := ParseStmts(src, false)
		if strings.HasPrefix(src, "POKE") {
			if err == nil {
				t.Errorf("%q: POKE sollte abgelehnt werden", src)
			}
			continue
		}
		if err != nil {
			t.Errorf("%q: %v", src, err)
		}
	}
}

func TestDirectOnly(t *testing.T) {
	if _, err := ParseStmts(`SAVE "x"`, false); err == nil {
		t.Error("SAVE im Programm sollte abgelehnt werden")
	}
	if _, err := ParseStmts(`SAVE "x"`, true); err != nil {
		t.Errorf("SAVE direkt: %v", err)
	}
}

func TestSyntaxErrorPosition(t *testing.T) {
	_, err := ParseStmts(`PRINT (1+2`, false)
	se, ok := err.(*SyntaxError)
	if !ok {
		t.Fatalf("kein SyntaxError: %v", err)
	}
	if se.Pos != 10 {
		t.Errorf("Pos = %d, erwartet 10", se.Pos)
	}
	if se.Msg == "" || !strings.Contains(se.Msg, "Klammer") {
		t.Errorf("Msg = %q", se.Msg)
	}
}

func TestLexGoTo(t *testing.T) {
	toks := Lex("GO TO 100")
	if toks[0].Kind != TokKeyword || toks[0].Text != "GOTO" {
		t.Fatalf("GO TO: %+v", toks[0])
	}
	toks = Lex(`REM hallo "welt"`)
	if toks[1].Kind != TokRem || toks[1].Text != `hallo "welt"` {
		t.Fatalf("REM: %+v", toks[1])
	}
	toks = Lex(`PRINT "sag ""hallo"""`)
	if toks[1].Kind != TokString || toks[1].Text != `sag "hallo"` {
		t.Fatalf("String: %+v", toks[1])
	}
}

func evalStr(t *testing.T, src string) Value {
	t.Helper()
	stmts := mustParse(t, "LET x$="+src)
	let := stmts[0].(*LetStmt)
	v, err := ConstEval(let.Value)
	if err != nil {
		t.Fatalf("ConstEval(%q): %v", src, err)
	}
	return v
}

func evalNum(t *testing.T, src string) float64 {
	t.Helper()
	stmts := mustParse(t, "LET x="+src)
	let := stmts[0].(*LetStmt)
	v, err := ConstEval(let.Value)
	if err != nil {
		t.Fatalf("ConstEval(%q): %v", src, err)
	}
	return v.N
}

func TestConstEval(t *testing.T) {
	cases := map[string]float64{
		"2+3*4":       14,
		"(2+3)*4":     20,
		"INT 2.7*10":  20, // functions bind tighter than *: (INT 2.7)*10
		"-2^2":        -4,
		"NOT 1=2":     1,
		"2>1 AND 3":   1,
		"7/2":         3.5,
		"ABS -5":      5,
		"LEN \"abc\"": 3,
		"CODE \"A\"":  65,
		"VAL \"42\"":  42,
		"SGN -9":      -1,
		"BIN 1010":    10,
	}
	for src, want := range cases {
		if got := evalNum(t, src); got != want {
			t.Errorf("%s = %v, erwartet %v", src, got, want)
		}
	}
}

func TestConstEvalStrings(t *testing.T) {
	stmts := mustParse(t, `LET x$="ab"+"cd"`)
	v, err := ConstEval(stmts[0].(*LetStmt).Value)
	if err != nil || v.S != "abcd" {
		t.Fatalf("Konkatenation: %v %v", v, err)
	}
	if v := evalStr(t, `STR$ 42`); v.S != "42" {
		t.Fatalf("STR$: %v", v)
	}
}
