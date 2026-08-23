package shell

import (
	"fmt"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/basic"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// Syntax highlighting colours (ink on white paper).
var (
	inkPlain   = zx.Paint{Ink: 0, Paper: 7, Bright: 8, Flash: 8}
	inkKeyword = zx.Paint{Ink: 1, Paper: 7, Bright: 8, Flash: 8} // blue
	inkString  = zx.Paint{Ink: 2, Paper: 7, Bright: 8, Flash: 8} // red
	inkComment = zx.Paint{Ink: 4, Paper: 7, Bright: 8, Flash: 8} // green
	inkNumber  = zx.Paint{Ink: 3, Paper: 7, Bright: 8, Flash: 8} // magenta
)

// listPen writes characters into the upper screen with wrapping.
type listPen struct {
	scr      *zx.Screen
	row, col int
	full     bool
}

func (p *listPen) put(r rune, paint zx.Paint, inverse bool) {
	if p.full {
		return
	}
	code, ok := zx.CodeFromRune(r)
	if !ok {
		code = '?'
	}
	p.scr.PutChar(p.row, p.col, code, paint, false, inverse)
	p.col++
	if p.col >= zx.Cols {
		p.col = 0
		p.row++
		if p.row >= zx.RowUpper {
			p.full = true
		}
	}
}

func (p *listPen) puts(s string, paint zx.Paint) {
	for _, r := range s {
		p.put(r, paint, false)
	}
}

func (p *listPen) newline() {
	if p.col != 0 {
		p.col = 0
		p.row++
	}
	if p.row >= zx.RowUpper {
		p.full = true
	}
}

// rowsFor estimates how many screen rows one program line needs.
func rowsFor(l *basic.Line) int {
	n := 6 + len([]rune(l.Src)) // "9999>" prefix plus text
	return (n + zx.Cols - 1) / zx.Cols
}

// renderListing draws the auto-listing into the upper screen, keeping
// the current line (marked with ">") visible.
func (sh *Shell) renderListing() {
	sh.scr.ClearLines(0, zx.RowUpper-1, zx.MakeAttr(0, 7, false, false))
	lines := sh.store.Sorted()
	if len(lines) == 0 {
		return
	}

	// Find the index of the current line (or the nearest one).
	cur := 0
	for i, l := range lines {
		if l.Num <= sh.curLine {
			cur = i
		}
	}
	if sh.listTop > cur {
		sh.listTop = cur
	}
	// Advance listTop until the current line fits on screen.
	for {
		rows := 0
		fits := false
		for i := sh.listTop; i < len(lines); i++ {
			rows += rowsFor(lines[i])
			if rows > zx.RowUpper {
				break
			}
			if i == cur {
				fits = true
				break
			}
		}
		if fits || sh.listTop >= cur {
			break
		}
		sh.listTop++
	}

	pen := &listPen{scr: sh.scr}
	for i := sh.listTop; i < len(lines) && !pen.full; i++ {
		sh.renderLine(pen, lines[i], lines[i].Num == sh.curLine)
		pen.newline()
	}
}

func (sh *Shell) renderLine(pen *listPen, l *basic.Line, current bool) {
	num := fmt.Sprintf("%4d", l.Num)
	pen.puts(num, inkPlain)
	if current {
		pen.put('>', inkPlain, true)
	} else {
		pen.put(' ', inkPlain, false)
	}
	toks := basic.Lex(l.Src)
	src := []rune(l.Src)
	pos := 0
	for _, t := range toks {
		if t.Kind == basic.TokEOF {
			break
		}
		for pos < t.Pos && pos < len(src) {
			pen.put(src[pos], inkPlain, false)
			pos++
		}
		paint := inkPlain
		switch t.Kind {
		case basic.TokKeyword:
			paint = inkKeyword
		case basic.TokString:
			paint = inkString
		case basic.TokRem:
			paint = inkComment
		case basic.TokNumber:
			paint = inkNumber
		case basic.TokBad:
			paint = inkString
		}
		for pos < t.End && pos < len(src) {
			pen.put(src[pos], paint, false)
			pos++
		}
	}
	for pos < len(src) {
		pen.put(src[pos], inkPlain, false)
		pos++
	}
}
