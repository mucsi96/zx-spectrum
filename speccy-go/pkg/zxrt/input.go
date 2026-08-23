package zxrt

import (
	"strconv"
	"strings"
	"time"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// INPUT uses the lower screen (rows 22/23), like the original.

type lowerState struct {
	prompt []rune
	paint  zx.Paint
}

func (rt *RT) InputBegin() {
	rt.lower = lowerState{paint: rt.paint()}
	rt.renderLower(nil, -1, 0)
}

func (rt *RT) InputEnd() {
	rt.lower = lowerState{}
	rt.S.ClearLines(zx.RowUpper, zx.Rows-1, rt.clsAttr())
}

// InputPrompt prints prompt items into the lower screen.
func (rt *RT) InputPrompt(items ...PItem) {
	for _, it := range items {
		switch it.kind {
		case 's':
			rt.lower.prompt = append(rt.lower.prompt, []rune(it.s)...)
		case 'n':
			rt.lower.prompt = append(rt.lower.prompt, []rune(zx.FormatNum(it.f))...)
		case '\'':
			rt.lower.prompt = append(rt.lower.prompt, ' ')
		case 'c':
			rt.SetColor(it.ckind, it.f, false)
			rt.lower.paint = rt.paint()
		}
	}
	rt.renderLower(nil, -1, 0)
}

// renderLower draws prompt + edit buffer into rows 22..23, with an
// optional flashing cursor (mode letter) at cursor position.
func (rt *RT) renderLower(edit []rune, cursor int, blink int) {
	attr := rt.clsAttr()
	rt.S.ClearLines(zx.RowUpper, zx.Rows-1, attr)
	text := append([]rune{}, rt.lower.prompt...)
	curScreen := -1
	if cursor >= 0 {
		text = append(text, edit[:cursor]...)
		curScreen = len(text)
		text = append(text, '\x00') // cursor placeholder
		text = append(text, edit[cursor:]...)
	} else {
		text = append(text, edit...)
	}
	// Keep the cursor visible: show the tail if the text overflows 2 rows.
	max := 2 * zx.Cols
	start := 0
	if len(text) > max {
		if curScreen >= 0 && curScreen >= max-1 {
			start = curScreen - (max - 8)
			if start < 0 {
				start = 0
			}
		}
		if len(text)-start > max {
			text = text[start : start+max]
		} else {
			text = text[start:]
		}
		if curScreen >= 0 {
			curScreen -= start
		}
	}
	p := rt.lower.paint
	for i, r := range text {
		row := zx.RowUpper + i/zx.Cols
		col := i % zx.Cols
		if row >= zx.Rows {
			break
		}
		if i == curScreen {
			// Flashing mode cursor, like the Spectrum's inverse "L".
			letter := byte('L')
			inv := blink%2 == 0
			rt.S.PutChar(row, col, letter, p, false, inv)
			continue
		}
		code, ok := zx.CodeFromRune(r)
		if !ok {
			code = '?'
		}
		rt.S.PutChar(row, col, code, p, false, false)
	}
}

// inputLine runs the little line editor in the lower screen.
func (rt *RT) inputLine() string {
	if rt.In == nil {
		// Headless: scripted input for tests.
		if len(rt.scriptInput) == 0 {
			Rep("8")
		}
		s := rt.scriptInput[0]
		rt.scriptInput = rt.scriptInput[1:]
		return s
	}
	var edit []rune
	cursor := 0
	caps := false
	blink := 0
	events := rt.In.Events()
	tick := time.NewTicker(160 * time.Millisecond)
	defer tick.Stop()
	rt.renderLower(edit, cursor, blink)
	for {
		select {
		case <-tick.C:
			blink++
			rt.renderLower(edit, cursor, blink)
		case ev, ok := <-events:
			if !ok {
				Rep("8")
			}
			mode := zx.ModeL
			if caps {
				mode = zx.ModeC
			}
			act := zx.Resolve(ev, mode)
			switch act.Type {
			case zx.ActEnter:
				return string(edit)
			case zx.ActBreak:
				Rep("H")
			case zx.ActQuit:
				Rep("H")
			case zx.ActCapsLock:
				caps = !caps
			case zx.ActDelete:
				if cursor > 0 {
					edit = append(edit[:cursor-1], edit[cursor:]...)
					cursor--
				}
			case zx.ActLeft:
				if cursor > 0 {
					cursor--
				}
			case zx.ActRight:
				if cursor < len(edit) {
					cursor++
				}
			case zx.ActText:
				if len(edit) < 200 {
					ins := []rune(act.Text)
					edit = append(edit[:cursor], append(ins, edit[cursor:]...)...)
					cursor += len(ins)
				}
			default:
				continue
			}
			rt.renderLower(edit, cursor, blink)
		}
	}
}

// InputNum asks until the input parses as a number.
func (rt *RT) InputNum() float64 {
	for {
		s := strings.TrimSpace(rt.inputLine())
		if s == "" {
			s = "0" // pressing just ENTER on a number is 0, kid-friendly
		}
		f, err := strconv.ParseFloat(s, 64)
		if err == nil {
			return f
		}
		if rt.In == nil {
			RepMsg("C", "das ist keine Zahl: "+s)
		}
		// Short beep, keep asking. The kid sees the text stay put.
		if rt.Beeper != nil {
			rt.Beeper.Beep(0.1, -12)
		}
	}
}

func (rt *RT) InputStr() string { return rt.inputLine() }

// SetScriptInput provides INPUT lines for headless runs.
func (rt *RT) SetScriptInput(lines []string) { rt.scriptInput = lines }
