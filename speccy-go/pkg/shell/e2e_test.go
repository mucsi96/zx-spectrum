package shell

import (
	"encoding/gob"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/basic"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/gogen"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zxrt"
)

// parseProgram parses "NN stmt" lines into the AST.
func parseProgram(t *testing.T, src string) []*basic.Line {
	t.Helper()
	var lines []*basic.Line
	for _, raw := range strings.Split(strings.TrimSpace(src), "\n") {
		raw = strings.TrimSpace(raw)
		if raw == "" {
			continue
		}
		i := 0
		for i < len(raw) && raw[i] >= '0' && raw[i] <= '9' {
			i++
		}
		num := 0
		for _, c := range raw[:i] {
			num = num*10 + int(c-'0')
		}
		rest := strings.TrimSpace(raw[i:])
		stmts, err := basic.ParseStmts(rest, false)
		if err != nil {
			t.Fatalf("Parse %q: %v", raw, err)
		}
		lines = append(lines, &basic.Line{Num: num, Stmts: stmts, Src: rest})
	}
	return lines
}

type runResult struct {
	report string
	screen *zx.Screen
}

// runBasic transpiles, builds and runs a program headless.
func runBasic(t *testing.T, src string, opt gogen.Options, inputLines []string) runResult {
	t.Helper()
	lines := parseProgram(t, src)
	goSrc, err := gogen.Generate(lines, opt)
	if err != nil {
		t.Fatalf("Generate: %v\n%s", err, goSrc)
	}

	dir := filepath.Join(cacheRoot(t), "run")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	b := NewBuilder(dir)
	if b.GoBin == "" {
		t.Skip("go toolchain not found")
	}
	bin, err := b.Build(goSrc)
	if err != nil {
		log, _ := os.ReadFile(filepath.Join(dir, "build.log"))
		t.Fatalf("Build: %v\n--- build.log ---\n%s\n--- generated ---\n%s", err, log, goSrc)
	}

	work := t.TempDir()
	dump := filepath.Join(work, "dump")
	report := filepath.Join(work, "report")
	vars := filepath.Join(work, "vars")
	env := append(os.Environ(),
		"SPECCY_DISPLAY=headless",
		"SPECCY_NOINPUT=1",
		"SPECCY_MUTE=1",
		"SPECCY_RUNCLS=1",
		"SPECCY_CLEAR=1",
		"SPECCY_DUMP="+dump,
		"SPECCY_REPORT="+report,
		"SPECCY_VARS="+vars,
	)
	if inputLines != nil {
		inp := filepath.Join(work, "input")
		os.WriteFile(inp, []byte(strings.Join(inputLines, "\n")), 0o644)
		env = append(env, "SPECCY_INPUT="+inp)
	}
	cmd := exec.Command(bin)
	cmd.Env = env
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("run: %v\n%s", err, out)
	}

	rep, err := os.ReadFile(report)
	if err != nil {
		t.Fatalf("report fehlt: %v", err)
	}
	f, err := os.Open(dump)
	if err != nil {
		t.Fatalf("dump fehlt: %v", err)
	}
	defer f.Close()
	var d zxrt.Dump
	if err := gob.NewDecoder(f).Decode(&d); err != nil {
		t.Fatalf("dump decode: %v", err)
	}
	s := zx.NewScreen()
	s.Restore(&d.Screen)
	return runResult{report: string(rep), screen: s}
}

// cacheRoot is shared across tests so the go build cache warms up once.
func cacheRoot(t *testing.T) string {
	dir := filepath.Join(os.TempDir(), "speccy-go-test-cache")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	return dir
}

func wantLine(t *testing.T, s *zx.Screen, row int, want string) {
	t.Helper()
	got := strings.TrimRight(s.TextLine(row), " ")
	if got != want {
		t.Errorf("Zeile %d: %q, erwartet %q", row, got, want)
	}
}

func TestHalloWelt(t *testing.T) {
	r := runBasic(t, `
10 PRINT "HALLO WELT"
20 LET a=2+3
30 PRINT a
`, gogen.Options{}, nil)
	wantLine(t, r.screen, 0, "HALLO WELT")
	wantLine(t, r.screen, 1, "5")
	if r.report != "0 OK, 30:1" {
		t.Errorf("report: %q", r.report)
	}
}

func TestSummeMitInput(t *testing.T) {
	r := runBasic(t, `
10 PRINT "Wie lautet die erste Zahl"
20 INPUT X
30 PRINT "Wie lautet die zweite Zahl"
40 INPUT Y
50 LET Q=X+Y
60 PRINT Q
`, gogen.Options{}, []string{"3", "4"})
	wantLine(t, r.screen, 2, "7")
}

func TestForUndGoto(t *testing.T) {
	r := runBasic(t, `
10 LET C=0
20 LET C=C+1
30 PRINT C;
40 IF C<5 THEN GO TO 20
50 PRINT
60 FOR Z=10 TO 12
70 PRINT Z
80 NEXT Z
`, gogen.Options{}, nil)
	wantLine(t, r.screen, 0, "12345")
	wantLine(t, r.screen, 1, "10")
	wantLine(t, r.screen, 3, "12")
}

func TestGosubUndStrings(t *testing.T) {
	r := runBasic(t, `
10 LET n$="Speccy"
20 GO SUB 100
30 PRINT n$(1 TO 4)
40 PRINT LEN n$
50 STOP
100 PRINT "Hallo, ";n$;"!"
110 RETURN
`, gogen.Options{}, nil)
	wantLine(t, r.screen, 0, "Hallo, Speccy!")
	wantLine(t, r.screen, 1, "Spec")
	wantLine(t, r.screen, 2, "6")
	if !strings.HasPrefix(r.report, "9 ") {
		t.Errorf("report: %q", r.report)
	}
}

func TestGrafik(t *testing.T) {
	r := runBasic(t, `
10 PLOT 0,0
20 DRAW 100,100
30 CIRCLE 128,88,20
`, gogen.Options{}, nil)
	// PLOT 0,0 is the bottom-left corner of the plot area.
	if !r.screen.Pixel(0, zx.PlotH-1) {
		t.Error("PLOT 0,0 fehlt")
	}
	if !r.screen.Pixel(100, zx.PlotH-1-100) {
		t.Error("DRAW Endpunkt fehlt")
	}
	if !r.screen.Pixel(148, zx.PlotH-1-88) {
		t.Error("CIRCLE Punkt fehlt")
	}
}

func TestDataReadUndDim(t *testing.T) {
	r := runBasic(t, `
10 DIM a(3)
20 FOR i=1 TO 3
30 READ a(i)
40 NEXT i
50 PRINT a(1)+a(2)+a(3)
60 DATA 5, 10, 20
`, gogen.Options{}, nil)
	wantLine(t, r.screen, 0, "35")
}

func TestFehlerReport(t *testing.T) {
	r := runBasic(t, `
10 PRINT 1/0
`, gogen.Options{}, nil)
	if !strings.HasPrefix(r.report, "6 ") || !strings.HasSuffix(r.report, "10:1") {
		t.Errorf("report: %q", r.report)
	}
}

// TestRatespiel runs (a deterministic variant of) the family's actual
// guessing game from programs/06-ratespiel.bas.
func TestRatespiel(t *testing.T) {
	r := runBasic(t, `
10 LET N=42
20 PRINT "Auf welche Zahl tippst du?"
30 INPUT G
40 IF G>N THEN GO TO 110
50 IF G<N THEN GO TO 130
60 PRINT "Gut gemacht! Das ist richtig"
70 PRINT "Noch ein Spiel?"
80 INPUT Q$
90 IF Q$="ja" THEN GO TO 10
100 STOP
110 PRINT "Zu gross! Bitte nochmal raten!"
120 GO TO 30
130 PRINT "ZU KLEIN! Bitte nochmal raten!"
140 GO TO 30
`, gogen.Options{}, []string{"50", "30", "42", "nein"})
	wantLine(t, r.screen, 1, "Zu gross! Bitte nochmal raten!")
	wantLine(t, r.screen, 2, "ZU KLEIN! Bitte nochmal raten!")
	wantLine(t, r.screen, 3, "Gut gemacht! Das ist richtig")
	if !strings.HasPrefix(r.report, "9 ") {
		t.Errorf("report: %q", r.report)
	}
}

func TestDirektModus(t *testing.T) {
	stmts, err := basic.ParseStmts(`PRINT "direkt": LET zz=41+1`, true)
	if err != nil {
		t.Fatal(err)
	}
	r := runBasic(t, `
10 PRINT "nie"
`, gogen.Options{Direct: stmts}, nil)
	wantLine(t, r.screen, 0, "direkt")
	// Line 10 must NOT have run: direct mode stops at the end of "line 0".
	wantLine(t, r.screen, 1, "")
}
