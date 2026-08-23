package basic

import (
	"strconv"
	"strings"
	"unicode"
)

// Lex splits one program line (without the line number) into tokens.
// It never fails: unrecognised input becomes TokBad tokens. The token
// stream always ends with TokEOF.
func Lex(src string) []Token {
	l := &lexer{src: []rune(src)}
	var out []Token
	for {
		t := l.next()
		out = append(out, t)
		if t.Kind == TokEOF {
			return out
		}
		// After REM the rest of the line is comment text.
		if t.Kind == TokKeyword && t.Text == "REM" {
			start := l.pos
			if start < len(l.src) && l.src[start] == ' ' {
				start++
			}
			text := string(l.src[start:])
			out = append(out, Token{Kind: TokRem, Text: text, Pos: start, End: len(l.src)})
			out = append(out, Token{Kind: TokEOF, Pos: len(l.src), End: len(l.src)})
			return out
		}
	}
}

type lexer struct {
	src []rune
	pos int
}

func (l *lexer) peek() rune {
	if l.pos >= len(l.src) {
		return 0
	}
	return l.src[l.pos]
}

func (l *lexer) at(i int) rune {
	if l.pos+i >= len(l.src) {
		return 0
	}
	return l.src[l.pos+i]
}

func isIdentStart(r rune) bool { return unicode.IsLetter(r) }
func isIdentPart(r rune) bool  { return unicode.IsLetter(r) || unicode.IsDigit(r) }
func isDigit(r rune) bool      { return r >= '0' && r <= '9' }

func (l *lexer) next() Token {
	for l.pos < len(l.src) && l.src[l.pos] == ' ' {
		l.pos++
	}
	start := l.pos
	if l.pos >= len(l.src) {
		return Token{Kind: TokEOF, Pos: start, End: start}
	}
	r := l.src[l.pos]

	// Numbers: 12, 12.5, .5, 1e3, 1.5e-2
	if isDigit(r) || (r == '.' && isDigit(l.at(1))) {
		i := l.pos
		for i < len(l.src) && isDigit(l.src[i]) {
			i++
		}
		if i < len(l.src) && l.src[i] == '.' {
			i++
			for i < len(l.src) && isDigit(l.src[i]) {
				i++
			}
		}
		if i < len(l.src) && (l.src[i] == 'e' || l.src[i] == 'E') {
			j := i + 1
			if j < len(l.src) && (l.src[j] == '+' || l.src[j] == '-') {
				j++
			}
			if j < len(l.src) && isDigit(l.src[j]) {
				for j < len(l.src) && isDigit(l.src[j]) {
					j++
				}
				i = j
			}
		}
		text := string(l.src[l.pos:i])
		l.pos = i
		f, err := strconv.ParseFloat(text, 64)
		if err != nil {
			return Token{Kind: TokBad, Text: text, Pos: start, End: i}
		}
		return Token{Kind: TokNumber, Text: text, Num: f, Pos: start, End: i}
	}

	// Strings: "..." with "" as an embedded quote.
	if r == '"' {
		i := l.pos + 1
		var sb strings.Builder
		for i < len(l.src) {
			if l.src[i] == '"' {
				if i+1 < len(l.src) && l.src[i+1] == '"' {
					sb.WriteRune('"')
					i += 2
					continue
				}
				i++
				l.pos = i
				return Token{Kind: TokString, Text: sb.String(), Pos: start, End: i}
			}
			sb.WriteRune(l.src[i])
			i++
		}
		l.pos = i
		return Token{Kind: TokBad, Text: sb.String(), Pos: start, End: i}
	}

	// Words: keywords or identifiers. Keywords may carry a trailing $.
	if isIdentStart(r) {
		i := l.pos
		for i < len(l.src) && isIdentPart(l.src[i]) {
			i++
		}
		word := string(l.src[l.pos:i])
		hasDollar := i < len(l.src) && l.src[i] == '$'
		upper := strings.ToUpper(word)

		// GO TO / GO SUB
		if upper == "GO" {
			j := i
			for j < len(l.src) && l.src[j] == ' ' {
				j++
			}
			k := j
			for k < len(l.src) && isIdentPart(l.src[k]) {
				k++
			}
			next := strings.ToUpper(string(l.src[j:k]))
			if next == "TO" {
				l.pos = k
				return Token{Kind: TokKeyword, Text: "GOTO", Pos: start, End: k}
			}
			if next == "SUB" {
				l.pos = k
				return Token{Kind: TokKeyword, Text: "GOSUB", Pos: start, End: k}
			}
		}
		if hasDollar {
			if canon, ok := keywords[upper+"$"]; ok {
				l.pos = i + 1
				return Token{Kind: TokKeyword, Text: canon, Pos: start, End: i + 1}
			}
			l.pos = i + 1
			return Token{Kind: TokIdent, Text: strings.ToLower(word), Str: true, Pos: start, End: i + 1}
		}
		if canon, ok := keywords[upper]; ok {
			l.pos = i
			return Token{Kind: TokKeyword, Text: canon, Pos: start, End: i}
		}
		l.pos = i
		return Token{Kind: TokIdent, Text: strings.ToLower(word), Pos: start, End: i}
	}

	// Operators and separators.
	two := ""
	if l.pos+1 < len(l.src) {
		two = string(l.src[l.pos : l.pos+2])
	}
	switch two {
	case "<=", ">=", "<>":
		l.pos += 2
		return Token{Kind: TokOp, Text: two, Pos: start, End: start + 2}
	}
	switch r {
	case '+', '-', '*', '/', '^', '=', '<', '>', '(', ')', ',', ';', ':', '\'':
		l.pos++
		return Token{Kind: TokOp, Text: string(r), Pos: start, End: start + 1}
	case '↑':
		l.pos++
		return Token{Kind: TokOp, Text: "^", Pos: start, End: start + 1}
	}
	l.pos++
	return Token{Kind: TokBad, Text: string(r), Pos: start, End: start + 1}
}
