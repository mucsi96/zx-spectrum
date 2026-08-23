package zxrt

import (
	"strings"
	"testing"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

func newTestRT() *RT {
	rt := New(zx.NewScreen(), &zx.HeadlessDisplay{}, nil, nil, NewVarStore())
	rt.Cls()
	return rt
}

func line(rt *RT, row int) string {
	return strings.TrimRight(rt.S.TextLine(row), " ")
}

func TestPrintSeparators(t *testing.T) {
	rt := newTestRT()
	rt.Stmt(10, 1)
	rt.Print(PNum(1), PSep(';'), PNum(2), PSep(','), PNum(3))
	if got := line(rt, 0); got != "12              3" {
		t.Fatalf("Komma-Zonen: %q", got)
	}
	rt.Print(PStr("a"), PSep('\''), PStr("b"))
	if line(rt, 1) != "a" || line(rt, 2) != "b" {
		t.Fatalf("Apostroph: %q / %q", line(rt, 1), line(rt, 2))
	}
	// Trailing semicolon suppresses the newline.
	rt.Print(PStr("x"), PSep(';'))
	rt.Print(PStr("y"))
	if line(rt, 3) != "xy" {
		t.Fatalf("Strichpunkt: %q", line(rt, 3))
	}
}

func TestPrintAtUndFarben(t *testing.T) {
	rt := newTestRT()
	rt.Stmt(10, 1)
	rt.Print(PAt(5, 10), PColor("INK", 2), PStr("rot"))
	if got := rt.S.CharAt(5, 10); got != 'r' {
		t.Fatalf("AT: %c", got)
	}
	if attr := rt.S.AttrAt(5, 10); attr&7 != 2 {
		t.Fatalf("INK: attr %08b", attr)
	}
	// Temporary colour must not stick after the next statement.
	rt.Stmt(20, 1)
	rt.Print(PAt(6, 0), PStr("x"))
	if attr := rt.S.AttrAt(6, 0); attr&7 != 0 {
		t.Fatalf("INK klebt: %08b", attr)
	}
}

func TestPrintWrapUndScroll(t *testing.T) {
	rt := newTestRT()
	rt.Stmt(10, 1)
	rt.Print(PStr(strings.Repeat("a", 40)))
	if len(line(rt, 0)) != 32 || len(line(rt, 1)) != 8 {
		t.Fatalf("Umbruch: %q / %q", line(rt, 0), line(rt, 1))
	}
	for i := 0; i < 30; i++ {
		rt.Print(PNum(float64(i)))
	}
	if line(rt, zx.RowUpper-1) != "29" {
		t.Fatalf("Scroll: unterste Zeile %q", line(rt, zx.RowUpper-1))
	}
}

func TestSliceHelpers(t *testing.T) {
	if got := Slice("Speccy", 2, 4, true, true); got != "pec" {
		t.Fatalf("Slice: %q", got)
	}
	if got := Slice("Speccy", 0, 3, false, true); got != "Spe" {
		t.Fatalf("Slice offen: %q", got)
	}
	if got := SliceAssign("aaaa", 2, 3, true, true, "XYZ"); got != "aXYa" {
		t.Fatalf("SliceAssign: %q", got)
	}
	if got := SliceAssign("aaaa", 2, 3, true, true, "X"); got != "aX a" {
		t.Fatalf("SliceAssign kurz: %q", got)
	}
}

func TestResolveLine(t *testing.T) {
	lines := []int{10, 20, 30}
	if ResolveLine(lines, 20) != 20 || ResolveLine(lines, 15) != 20 {
		t.Fatal("ResolveLine")
	}
	if ResolveLine(lines, 31) != -1 {
		t.Fatal("ResolveLine hinter dem Ende")
	}
}

func TestReportPanics(t *testing.T) {
	defer func() {
		r := recover()
		rep, ok := r.(*Report)
		if !ok || rep.Code != "6" {
			t.Fatalf("Report: %v", r)
		}
	}()
	Div(1, 0)
}

func TestPlotKoordinaten(t *testing.T) {
	rt := newTestRT()
	rt.Stmt(10, 1)
	rt.Plot(0, 0)
	if !rt.S.Pixel(0, zx.PlotH-1) {
		t.Fatal("PLOT 0,0 ist unten links")
	}
	if rt.PointF(0, 0) != 1 {
		t.Fatal("POINT")
	}
	func() {
		defer func() {
			if r := recover(); r == nil {
				t.Fatal("PLOT 0,180 muss Fehler B geben")
			}
		}()
		rt.Plot(0, 180)
	}()
}
