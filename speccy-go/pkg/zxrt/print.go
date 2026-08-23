package zxrt

import "github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"

// PItem is one PRINT item, built by generated code.
type PItem struct {
	kind  byte // 's' string, 'n' number, ';' ',' '\'' separators, '@' AT, 't' TAB, 'c' colour
	s     string
	f, f2 float64
	ckind string
}

func PStr(s string) PItem    { return PItem{kind: 's', s: s} }
func PNum(f float64) PItem   { return PItem{kind: 'n', f: f} }
func PSep(sep byte) PItem    { return PItem{kind: sep} }
func PAt(y, x float64) PItem { return PItem{kind: '@', f: y, f2: x} }
func PTab(n float64) PItem   { return PItem{kind: 't', f: n} }
func PColor(k string, v float64) PItem {
	return PItem{kind: 'c', ckind: k, f: v}
}

// Print implements the PRINT statement on the upper screen.
func (rt *RT) Print(items ...PItem) {
	newline := true
	if len(items) > 0 {
		last := items[len(items)-1]
		if last.kind != 's' && last.kind != 'n' {
			newline = false
		}
		if last.kind == ',' {
			newline = false
		}
	}
	for _, it := range items {
		switch it.kind {
		case 's':
			rt.printStr(it.s)
		case 'n':
			rt.printStr(zx.FormatNum(it.f))
		case ';':
			// nothing
		case ',':
			rt.commaTab()
		case '\'':
			rt.newLine()
		case '@':
			y, x := round(it.f), round(it.f2)
			if y < 0 || y >= zx.RowUpper || x < 0 || x >= zx.Cols {
				Rep("5")
			}
			rt.atRow, rt.atCol = y, x
		case 't':
			n := round(it.f)
			if n < 0 {
				n = 0
			}
			n %= zx.Cols
			if n < rt.atCol {
				rt.newLine()
			}
			rt.atCol = n
		case 'c':
			rt.SetColor(it.ckind, it.f, false)
		}
	}
	if newline {
		rt.newLine()
	}
}

func (rt *RT) printStr(s string) {
	for _, r := range s {
		if r == '\r' || r == '\n' {
			rt.newLine()
			continue
		}
		code, ok := zx.CodeFromRune(r)
		if !ok {
			code = '?'
		}
		rt.ensureRow()
		rt.S.PutChar(rt.atRow, rt.atCol, code, rt.paint(), rt.effOver(), rt.effInverse())
		rt.atCol++
		if rt.atCol >= zx.Cols {
			rt.newLine()
		}
	}
}

// newLine only moves the position; scrolling happens lazily when the
// next character is printed — like the original, so a trailing newline
// does not scroll output away.
func (rt *RT) newLine() {
	rt.atCol = 0
	rt.atRow++
}

func (rt *RT) ensureRow() {
	for rt.atRow >= zx.RowUpper {
		rt.S.ScrollUp(rt.clsAttr())
		rt.atRow--
	}
}

func (rt *RT) commaTab() {
	if rt.atCol == 0 {
		rt.atCol = 16
		return
	}
	if rt.atCol < 16 {
		rt.atCol = 16
	} else {
		rt.newLine()
	}
}

// PrintAt is a convenience for the shell (listing, messages).
func (rt *RT) PrintPos() (int, int) { return rt.atRow, rt.atCol }
func (rt *RT) SetPrintPos(row, col int) {
	rt.atRow, rt.atCol = row, col
}
