package zx

// Cursor / entry modes of the 48K editor.
type Mode int

const (
	ModeK Mode = iota // keyword
	ModeL             // letters
	ModeC             // caps lock letters
	ModeE             // extended
	ModeG             // graphics
)

func (m Mode) Letter() byte {
	switch m {
	case ModeK:
		return 'K'
	case ModeC:
		return 'C'
	case ModeE:
		return 'E'
	case ModeG:
		return 'G'
	}
	return 'L'
}

// ActionType classifies what a key press means for the editor.
type ActionType int

const (
	ActNone ActionType = iota
	ActText            // insert Action.Text
	ActEnter
	ActDelete // delete left of cursor
	ActLeft
	ActRight
	ActUp
	ActDown
	ActEdit     // CS+1: bring current line down for editing
	ActCapsLock // CS+2
	ActGraphics // CS+9
	ActExtended // CS+SS pressed together
	ActBreak    // CS+Space (also host Esc)
	ActQuit     // host F10
)

// Action is the editor-level meaning of one key press.
type Action struct {
	Type ActionType
	Text string
	Word bool // Text is a keyword/function name that wants spaces around it
}

type kmEntry struct {
	Text string
	Word bool
}

var keyLetters = map[ZXKey]byte{
	KQ: 'q', KW: 'w', KE: 'e', KR: 'r', KT: 't', KY: 'y', KU: 'u', KI: 'i', KO: 'o', KP: 'p',
	KA: 'a', KS: 's', KD: 'd', KF: 'f', KG: 'g', KH: 'h', KJ: 'j', KK: 'k', KL: 'l',
	KZ: 'z', KX: 'x', KC: 'c', KV: 'v', KB: 'b', KN: 'n', KM: 'm',
}

var keyDigits = map[ZXKey]byte{
	K1: '1', K2: '2', K3: '3', K4: '4', K5: '5', K6: '6', K7: '7', K8: '8', K9: '9', K0: '0',
}

// K mode: one key press, one keyword — exactly as printed on the 48K keys.
var kKeywords = map[ZXKey]string{
	KA: "NEW", KB: "BORDER", KC: "CONT", KD: "DIM", KE: "REM", KF: "FOR",
	KG: "GO TO", KH: "GO SUB", KI: "INPUT", KJ: "LOAD", KK: "LIST", KL: "LET",
	KM: "PAUSE", KN: "NEXT", KO: "POKE", KP: "PRINT", KQ: "PLOT", KR: "RUN",
	KS: "SAVE", KT: "RANDOMIZE", KU: "IF", KV: "CLS", KW: "DRAW", KX: "CLEAR",
	KY: "RETURN", KZ: "COPY",
}

// Symbol shift: the red symbols/words on the keys.
var ssMap = map[ZXKey]kmEntry{
	K1: {"!", false}, K2: {"@", false}, K3: {"#", false}, K4: {"$", false}, K5: {"%", false},
	K6: {"&", false}, K7: {"'", false}, K8: {"(", false}, K9: {")", false}, K0: {"_", false},
	KQ: {"<=", false}, KW: {"<>", false}, KE: {">=", false}, KR: {"<", false}, KT: {">", false},
	KY: {"AND", true}, KU: {"OR", true}, KI: {"AT", true}, KO: {";", false}, KP: {"\"", false},
	KA: {"STOP", true}, KS: {"NOT", true}, KD: {"STEP", true}, KF: {"TO", true}, KG: {"THEN", true},
	KH: {"^", false}, KJ: {"-", false}, KK: {"+", false}, KL: {"=", false},
	KZ: {":", false}, KX: {"£", false}, KC: {"?", false}, KV: {"/", false}, KB: {"*", false},
	KN: {",", false}, KM: {".", false},
}

// Extended mode (green words above the keys).
var eMap = map[ZXKey]kmEntry{
	KQ: {"SIN", true}, KW: {"COS", true}, KE: {"TAN", true}, KR: {"INT", true}, KT: {"RND", true},
	KY: {"STR$", true}, KU: {"CHR$", true}, KI: {"CODE", true}, KO: {"PEEK", true}, KP: {"TAB", true},
	KA: {"READ", true}, KS: {"RESTORE", true}, KD: {"DATA", true}, KF: {"SGN", true}, KG: {"ABS", true},
	KH: {"SQR", true}, KJ: {"VAL", true}, KK: {"LEN", true}, KL: {"USR", true},
	KZ: {"LN", true}, KX: {"EXP", true}, KC: {"LPRINT", true}, KV: {"LLIST", true}, KB: {"BIN", true},
	KN: {"INKEY$", true}, KM: {"PI", true},
}

// Extended mode + symbol shift (red words below the keys).
var essMap = map[ZXKey]kmEntry{
	KQ: {"ASN", true}, KW: {"ACS", true}, KE: {"ATN", true}, KR: {"VERIFY", true}, KT: {"MERGE", true},
	KY: {"[", false}, KU: {"]", false}, KI: {"IN", true}, KO: {"OUT", true}, KP: {"©", false},
	KA: {"~", false}, KS: {"|", false}, KD: {"\\", false}, KF: {"{", false}, KG: {"}", false},
	KH: {"CIRCLE", true}, KJ: {"VAL$", true}, KK: {"SCREEN$", true}, KL: {"ATTR", true},
	KZ: {"BEEP", true}, KX: {"INK", true}, KC: {"PAPER", true}, KV: {"FLASH", true},
	KB: {"BRIGHT", true}, KN: {"OVER", true}, KM: {"INVERSE", true},
	K1: {"DEF FN", true}, K2: {"FN", true}, K3: {"LINE", true}, K4: {"OPEN #", true},
	K5: {"CLOSE #", true}, K6: {"MOVE", true}, K7: {"ERASE", true}, K8: {"POINT", true},
	K9: {"CAT", true}, K0: {"FORMAT", true},
}

// Resolve translates a key-down event into an editor action, given the
// effective cursor mode.
func Resolve(ev Event, mode Mode) Action {
	if !ev.Down {
		return Action{}
	}
	switch ev.Key {
	case KQuit:
		return Action{Type: ActQuit}
	case KEnter:
		return Action{Type: ActEnter}
	case KSpace:
		if ev.CS {
			return Action{Type: ActBreak}
		}
		return Action{Type: ActText, Text: " "}
	case KNone:
		return Action{}
	}

	// Graphics mode: block graphics on 1..8, UDGs on the letters.
	if mode == ModeG {
		if d, ok := keyDigits[ev.Key]; ok {
			switch {
			case d == '9' && ev.CS:
				return Action{Type: ActGraphics}
			case d == '0':
				if ev.CS {
					return Action{Type: ActDelete}
				}
				return Action{}
			case d >= '1' && d <= '8':
				bits := int(d - '0')
				if ev.CS {
					bits ^= 15
				}
				return Action{Type: ActText, Text: string(BlockRune(bits))}
			}
			return Action{}
		}
		if l, ok := keyLetters[ev.Key]; ok && l >= 'a' && l <= 'u' {
			return Action{Type: ActText, Text: string(UDGRuneBase + rune(l-'a'))}
		}
		return Action{}
	}

	// Extended mode.
	if mode == ModeE {
		var e kmEntry
		var ok bool
		if ev.SS || ev.CS {
			e, ok = essMap[ev.Key]
		} else {
			e, ok = eMap[ev.Key]
		}
		if !ok {
			return Action{}
		}
		return Action{Type: ActText, Text: e.Text, Word: e.Word}
	}

	// Symbol shift wins everywhere outside E/G modes.
	if ev.SS {
		if e, ok := ssMap[ev.Key]; ok {
			return Action{Type: ActText, Text: e.Text, Word: e.Word}
		}
		return Action{}
	}

	// Caps-shifted digits: editor controls.
	if d, ok := keyDigits[ev.Key]; ok {
		if ev.CS {
			switch d {
			case '1':
				return Action{Type: ActEdit}
			case '2':
				return Action{Type: ActCapsLock}
			case '3', '4':
				return Action{} // true/inverse video: not supported
			case '5':
				return Action{Type: ActLeft}
			case '6':
				return Action{Type: ActDown}
			case '7':
				return Action{Type: ActUp}
			case '8':
				return Action{Type: ActRight}
			case '9':
				return Action{Type: ActGraphics}
			case '0':
				return Action{Type: ActDelete}
			}
		}
		return Action{Type: ActText, Text: string(d)}
	}

	if l, ok := keyLetters[ev.Key]; ok {
		if mode == ModeK {
			return Action{Type: ActText, Text: kKeywords[ev.Key], Word: true}
		}
		if ev.CS || mode == ModeC {
			return Action{Type: ActText, Text: string(l - 32)}
		}
		return Action{Type: ActText, Text: string(l)}
	}
	return Action{}
}

// Inkey returns the INKEY$ string for the current matrix state: the
// character of the first held key, "" if nothing useful is held.
// Cursor keys give the classic codes 8..11, ENTER gives code 13.
func Inkey(m *Matrix) string {
	k := m.FirstDown()
	if k == KNone {
		return ""
	}
	cs, ss := m.Down(KCS), m.Down(KSS)
	switch k {
	case KEnter:
		return "\r"
	case KSpace:
		return " "
	}
	if d, ok := keyDigits[k]; ok {
		if cs {
			switch d {
			case '5':
				return "\x08" // left
			case '6':
				return "\x0a" // down
			case '7':
				return "\x0b" // up
			case '8':
				return "\x09" // right
			case '0':
				return "\x0c" // delete
			}
		}
		if ss {
			if e := ssMap[k]; len(e.Text) == 1 && !e.Word {
				return e.Text
			}
			return ""
		}
		return string(d)
	}
	if l, ok := keyLetters[k]; ok {
		if ss {
			if e := ssMap[k]; len(e.Text) == 1 && !e.Word {
				return e.Text
			}
			return ""
		}
		if cs {
			return string(l - 32)
		}
		return string(l)
	}
	return ""
}
