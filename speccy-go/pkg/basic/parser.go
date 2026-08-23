package basic

import (
	"fmt"
	"strings"
)

// SyntaxError carries a German message and the rune position in the line
// where the parser gave up — the shell puts the flashing "?" there.
type SyntaxError struct {
	Pos int
	Msg string
}

func (e *SyntaxError) Error() string { return e.Msg }

// unsupported keywords: recognised so the error can say so nicely.
var unsupported = map[string]bool{
	"CONT": true, "COPY": true, "POKE": true, "PEEK": true, "USR": true,
	"IN": true, "OUT": true, "VAL$": true, "MERGE": true, "VERIFY": true,
	"DEF": true, "FN": true, "OPEN": true, "CLOSE": true, "MOVE": true,
	"FORMAT": true, "LINE": true,
}

type parser struct {
	toks   []Token
	i      int
	direct bool
}

// ParseStmts parses the statements of one line (without the line
// number). direct selects direct-command mode, where RUN, LIST, NEW,
// SAVE, LOAD, CAT and ERASE are allowed.
func ParseStmts(src string, direct bool) ([]Stmt, error) {
	p := &parser{toks: Lex(src), direct: direct}
	var stmts []Stmt
	for {
		for p.is(":") {
			p.i++
		}
		if p.tok().Kind == TokEOF {
			break
		}
		s, err := p.statement()
		if err != nil {
			return nil, err
		}
		stmts = append(stmts, s)
		if p.tok().Kind == TokEOF {
			break
		}
		if !p.is(":") {
			return nil, p.errHere("hier fehlt ein Doppelpunkt oder das Zeilenende")
		}
	}
	if len(stmts) == 0 {
		return nil, &SyntaxError{Pos: 0, Msg: "leere Zeile"}
	}
	return stmts, nil
}

func (p *parser) tok() Token { return p.toks[p.i] }

func (p *parser) is(op string) bool {
	t := p.tok()
	return t.Kind == TokOp && t.Text == op
}

func (p *parser) isKw(kw string) bool {
	t := p.tok()
	return t.Kind == TokKeyword && t.Text == kw
}

func (p *parser) accept(op string) bool {
	if p.is(op) {
		p.i++
		return true
	}
	return false
}

func (p *parser) acceptKw(kw string) bool {
	if p.isKw(kw) {
		p.i++
		return true
	}
	return false
}

func (p *parser) expect(op, what string) error {
	if !p.accept(op) {
		return p.errHere("hier fehlt " + what)
	}
	return nil
}

func (p *parser) errHere(msg string) error {
	return &SyntaxError{Pos: p.tok().Pos, Msg: msg}
}

func (p *parser) errAt(t Token, msg string) error {
	return &SyntaxError{Pos: t.Pos, Msg: msg}
}

func (p *parser) atEnd() bool {
	return p.tok().Kind == TokEOF || p.is(":")
}

// ---------- statements ----------

func (p *parser) statement() (Stmt, error) {
	t := p.tok()
	switch t.Kind {
	case TokKeyword:
		if unsupported[t.Text] {
			return nil, p.errAt(t, fmt.Sprintf("%s kennt Speccy-Go nicht", t.Text))
		}
		p.i++
		switch t.Text {
		case "REM":
			text := ""
			if p.tok().Kind == TokRem {
				text = p.tok().Text
				p.i++
			}
			return &RemStmt{Text: text}, nil
		case "LET":
			return p.letStmt(true)
		case "PRINT":
			items, err := p.printItems()
			if err != nil {
				return nil, err
			}
			return &PrintStmt{Items: items}, nil
		case "INPUT":
			return p.inputStmt()
		case "IF":
			return p.ifStmt()
		case "FOR":
			return p.forStmt()
		case "NEXT":
			v, err := p.numVarName()
			if err != nil {
				return nil, err
			}
			return &NextStmt{Var: v}, nil
		case "GOTO":
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &GotoStmt{Target: e}, nil
		case "GOSUB":
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &GosubStmt{Target: e}, nil
		case "RETURN":
			return &ReturnStmt{}, nil
		case "CLS":
			return &ClsStmt{}, nil
		case "STOP":
			return &StopStmt{}, nil
		case "CLEAR":
			if !p.atEnd() { // CLEAR 32768 etc: address ignored
				if _, err := p.numExpr(); err != nil {
					return nil, err
				}
			}
			return &ClearStmt{}, nil
		case "NEW":
			if err := p.directOnly(t); err != nil {
				return nil, err
			}
			return &NewStmt{}, nil
		case "RUN":
			var start Expr
			if !p.atEnd() {
				e, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				start = e
			}
			return &RunStmt{Start: start}, nil
		case "LIST":
			if err := p.directOnly(t); err != nil {
				return nil, err
			}
			var start Expr
			if !p.atEnd() {
				e, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				start = e
			}
			return &ListStmt{Start: start}, nil
		case "SAVE":
			if err := p.directOnly(t); err != nil {
				return nil, err
			}
			e, err := p.strExpr()
			if err != nil {
				return nil, err
			}
			if p.isKw("LINE") {
				return nil, p.errHere("SAVE ... LINE wird nicht unterstuetzt")
			}
			return &SaveStmt{Name: e}, nil
		case "LOAD":
			if err := p.directOnly(t); err != nil {
				return nil, err
			}
			e, err := p.strExpr()
			if err != nil {
				return nil, err
			}
			return &LoadStmt{Name: e}, nil
		case "CAT":
			if err := p.directOnly(t); err != nil {
				return nil, err
			}
			return &CatStmt{}, nil
		case "ERASE":
			if err := p.directOnly(t); err != nil {
				return nil, err
			}
			e, err := p.strExpr()
			if err != nil {
				return nil, err
			}
			return &EraseStmt{Name: e}, nil
		case "BORDER":
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &BorderStmt{E: e}, nil
		case "INK", "PAPER", "BRIGHT", "FLASH", "INVERSE", "OVER":
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &ColorStmt{Kind: t.Text, E: e}, nil
		case "PLOT":
			colors, err := p.colorPrefix()
			if err != nil {
				return nil, err
			}
			x, y, err := p.twoNumArgs()
			if err != nil {
				return nil, err
			}
			return &PlotStmt{Colors: colors, X: x, Y: y}, nil
		case "DRAW":
			colors, err := p.colorPrefix()
			if err != nil {
				return nil, err
			}
			x, y, err := p.twoNumArgs()
			if err != nil {
				return nil, err
			}
			var angle Expr
			if p.accept(",") {
				a, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				angle = a
			}
			return &DrawStmt{Colors: colors, X: x, Y: y, Angle: angle}, nil
		case "CIRCLE":
			colors, err := p.colorPrefix()
			if err != nil {
				return nil, err
			}
			x, y, err := p.twoNumArgs()
			if err != nil {
				return nil, err
			}
			if err := p.expect(",", "ein Komma (CIRCLE x,y,radius)"); err != nil {
				return nil, err
			}
			r, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &CircleStmt{Colors: colors, X: x, Y: y, R: r}, nil
		case "PAUSE":
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &PauseStmt{E: e}, nil
		case "BEEP":
			d, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			if err := p.expect(",", "ein Komma (BEEP dauer,ton)"); err != nil {
				return nil, err
			}
			pt, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			return &BeepStmt{Dur: d, Pitch: pt}, nil
		case "RANDOMIZE":
			var e Expr
			if !p.atEnd() {
				x, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				e = x
			}
			return &RandomizeStmt{E: e}, nil
		case "DIM":
			return p.dimStmt()
		case "READ":
			return p.readStmt()
		case "DATA":
			return p.dataStmt()
		case "RESTORE":
			var e Expr
			if !p.atEnd() {
				x, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				e = x
			}
			return &RestoreStmt{Line: e}, nil
		}
		return nil, p.errAt(t, fmt.Sprintf("%s kann hier nicht stehen", t.Text))
	case TokIdent:
		// assignment without LET
		return p.letStmt(false)
	}
	return nil, p.errAt(t, "hier muss ein Befehl stehen")
}

func (p *parser) directOnly(t Token) error {
	if !p.direct {
		return p.errAt(t, t.Text+" geht nur direkt (ohne Zeilennummer)")
	}
	return nil
}

func (p *parser) letStmt(explicit bool) (Stmt, error) {
	ref, err := p.varRef()
	if err != nil {
		return nil, err
	}
	eq := p.tok()
	if err := p.expect("=", "ein ="); err != nil {
		return nil, err
	}
	val, err := p.expr()
	if err != nil {
		return nil, err
	}
	wantStr := ref.Str
	if (val.Type() == TStr) != wantStr {
		return nil, p.errAt(eq, "Zahl und Text passen hier nicht zusammen")
	}
	_ = explicit
	return &LetStmt{Target: ref, Value: val}, nil
}

// varRef parses an assignable variable: a, a$, a(i,j), a$(i) or a$(x TO y).
func (p *parser) varRef() (*VarRef, error) {
	t := p.tok()
	if t.Kind != TokIdent {
		if t.Kind == TokKeyword {
			return nil, p.errAt(t, t.Text+" ist ein fester Befehl und kann kein Variablenname sein")
		}
		return nil, p.errAt(t, "hier fehlt ein Variablenname")
	}
	p.i++
	ref := &VarRef{Name: t.Text, Str: t.Str}
	if !p.accept("(") {
		return ref, nil
	}
	// a$( TO x)
	if p.acceptKw("TO") {
		if !ref.Str {
			return nil, p.errAt(t, "nur Textvariablen (mit $) kann man zerschneiden")
		}
		ref.HasSlice = true
		if !p.is(")") {
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			ref.SliceTo = e
		}
		return ref, p.expect(")", "die Klammer zu )")
	}
	first, err := p.numExpr()
	if err != nil {
		return nil, err
	}
	if p.acceptKw("TO") {
		if !ref.Str {
			return nil, p.errAt(t, "nur Textvariablen (mit $) kann man zerschneiden")
		}
		ref.HasSlice = true
		ref.SliceFrom = first
		if !p.is(")") {
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			ref.SliceTo = e
		}
		return ref, p.expect(")", "die Klammer zu )")
	}
	ref.Indices = []Expr{first}
	for p.accept(",") {
		e, err := p.numExpr()
		if err != nil {
			return nil, err
		}
		ref.Indices = append(ref.Indices, e)
	}
	return ref, p.expect(")", "die Klammer zu )")
}

func (p *parser) numVarName() (string, error) {
	t := p.tok()
	if t.Kind != TokIdent || t.Str {
		return "", p.errHere("hier fehlt ein Zaehler-Name (z.B. n)")
	}
	p.i++
	return t.Text, nil
}

var colorKinds = map[string]bool{
	"INK": true, "PAPER": true, "BRIGHT": true, "FLASH": true,
	"INVERSE": true, "OVER": true,
}

// colorPrefix parses the "INK 2; BRIGHT 1;" prefix of PLOT/DRAW/CIRCLE.
func (p *parser) colorPrefix() ([]*ItemColor, error) {
	var out []*ItemColor
	for p.tok().Kind == TokKeyword && colorKinds[p.tok().Text] {
		kind := p.tok().Text
		p.i++
		e, err := p.numExpr()
		if err != nil {
			return nil, err
		}
		out = append(out, &ItemColor{Kind: kind, E: e})
		if err := p.expect(";", "ein Strichpunkt ; nach der Farbe"); err != nil {
			return nil, err
		}
	}
	return out, nil
}

func (p *parser) twoNumArgs() (Expr, Expr, error) {
	x, err := p.numExpr()
	if err != nil {
		return nil, nil, err
	}
	if err := p.expect(",", "ein Komma zwischen den Zahlen"); err != nil {
		return nil, nil, err
	}
	y, err := p.numExpr()
	if err != nil {
		return nil, nil, err
	}
	return x, y, nil
}

func (p *parser) printItems() ([]PrintItem, error) {
	var items []PrintItem
	for !p.atEnd() {
		t := p.tok()
		switch {
		case p.is(";"):
			p.i++
			items = append(items, &ItemSep{Sep: ';'})
		case p.is(","):
			p.i++
			items = append(items, &ItemSep{Sep: ','})
		case p.is("'"):
			p.i++
			items = append(items, &ItemSep{Sep: '\''})
		case t.Kind == TokKeyword && t.Text == "AT":
			p.i++
			y, x, err := p.twoNumArgs()
			if err != nil {
				return nil, err
			}
			items = append(items, &ItemAt{Y: y, X: x})
		case t.Kind == TokKeyword && t.Text == "TAB":
			p.i++
			n, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			items = append(items, &ItemTab{N: n})
		case t.Kind == TokKeyword && colorKinds[t.Text]:
			p.i++
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			items = append(items, &ItemColor{Kind: t.Text, E: e})
		default:
			e, err := p.expr()
			if err != nil {
				return nil, err
			}
			items = append(items, &ItemExpr{E: e})
		}
	}
	return items, nil
}

func (p *parser) inputStmt() (Stmt, error) {
	var items []InputItem
	for !p.atEnd() {
		t := p.tok()
		switch {
		case p.is(";") || p.is(","):
			p.i++
			items = append(items, InputItem{Prompt: &ItemSep{Sep: ';'}})
		case p.is("'"):
			p.i++
			items = append(items, InputItem{Prompt: &ItemSep{Sep: '\''}})
		case t.Kind == TokString:
			p.i++
			items = append(items, InputItem{Prompt: &ItemExpr{E: &StrLit{S: t.Text}}})
		case t.Kind == TokKeyword && t.Text == "AT":
			p.i++
			y, x, err := p.twoNumArgs()
			if err != nil {
				return nil, err
			}
			items = append(items, InputItem{Prompt: &ItemAt{Y: y, X: x}})
		case t.Kind == TokIdent:
			ref, err := p.varRef()
			if err != nil {
				return nil, err
			}
			if ref.HasSlice {
				return nil, p.errAt(t, "bei INPUT bitte eine ganze Variable angeben")
			}
			items = append(items, InputItem{Var: ref})
		default:
			return nil, p.errAt(t, "bei INPUT: Text in Anfuehrungszeichen oder eine Variable")
		}
	}
	hasVar := false
	for _, it := range items {
		if it.Var != nil {
			hasVar = true
		}
	}
	if !hasVar {
		return nil, p.errHere("bei INPUT fehlt die Variable")
	}
	return &InputStmt{Items: items}, nil
}

func (p *parser) ifStmt() (Stmt, error) {
	cond, err := p.expr()
	if err != nil {
		return nil, err
	}
	if cond.Type() != TNum {
		return nil, p.errHere("nach IF muss ein Vergleich oder eine Zahl stehen")
	}
	if !p.acceptKw("THEN") {
		return nil, p.errHere("nach IF fehlt THEN")
	}
	var then []Stmt
	for {
		for p.is(":") {
			p.i++
		}
		if p.tok().Kind == TokEOF {
			break
		}
		s, err := p.statement()
		if err != nil {
			return nil, err
		}
		then = append(then, s)
		if p.tok().Kind == TokEOF {
			break
		}
		if !p.is(":") {
			return nil, p.errHere("hier fehlt ein Doppelpunkt oder das Zeilenende")
		}
	}
	if len(then) == 0 {
		return nil, p.errHere("nach THEN fehlt ein Befehl")
	}
	return &IfStmt{Cond: cond, Then: then}, nil
}

func (p *parser) forStmt() (Stmt, error) {
	v, err := p.numVarName()
	if err != nil {
		return nil, err
	}
	if err := p.expect("=", "ein = (FOR n=1 TO 10)"); err != nil {
		return nil, err
	}
	from, err := p.numExpr()
	if err != nil {
		return nil, err
	}
	if !p.acceptKw("TO") {
		return nil, p.errHere("hier fehlt TO (FOR n=1 TO 10)")
	}
	to, err := p.numExpr()
	if err != nil {
		return nil, err
	}
	var step Expr
	if p.acceptKw("STEP") {
		s, err := p.numExpr()
		if err != nil {
			return nil, err
		}
		step = s
	}
	return &ForStmt{Var: v, From: from, To: to, Step: step}, nil
}

func (p *parser) dimStmt() (Stmt, error) {
	t := p.tok()
	if t.Kind != TokIdent {
		return nil, p.errHere("nach DIM fehlt der Name der Tabelle")
	}
	p.i++
	if err := p.expect("(", "eine Klammer auf ("); err != nil {
		return nil, err
	}
	var dims []Expr
	for {
		e, err := p.numExpr()
		if err != nil {
			return nil, err
		}
		dims = append(dims, e)
		if !p.accept(",") {
			break
		}
	}
	if err := p.expect(")", "die Klammer zu )"); err != nil {
		return nil, err
	}
	return &DimStmt{Name: t.Text, Str: t.Str, Dims: dims}, nil
}

func (p *parser) readStmt() (Stmt, error) {
	var targets []*VarRef
	for {
		t := p.tok()
		ref, err := p.varRef()
		if err != nil {
			return nil, err
		}
		if ref.HasSlice {
			return nil, p.errAt(t, "bei READ bitte eine ganze Variable angeben")
		}
		targets = append(targets, ref)
		if !p.accept(",") {
			break
		}
	}
	return &ReadStmt{Targets: targets}, nil
}

func (p *parser) dataStmt() (Stmt, error) {
	var vals []DataValue
	for {
		t := p.tok()
		switch {
		case t.Kind == TokString:
			p.i++
			vals = append(vals, DataValue{IsStr: true, S: t.Text})
		case t.Kind == TokNumber:
			p.i++
			vals = append(vals, DataValue{N: t.Num})
		case p.is("-") || p.is("+"):
			neg := p.is("-")
			p.i++
			n := p.tok()
			if n.Kind != TokNumber {
				return nil, p.errHere("nach dem Vorzeichen fehlt eine Zahl")
			}
			p.i++
			v := n.Num
			if neg {
				v = -v
			}
			vals = append(vals, DataValue{N: v})
		default:
			return nil, p.errAt(t, "DATA braucht Zahlen oder Text in Anfuehrungszeichen")
		}
		if !p.accept(",") {
			break
		}
	}
	return &DataStmt{Values: vals}, nil
}

// ---------- expressions ----------

func (p *parser) expr() (Expr, error) { return p.orExpr() }

func (p *parser) numExpr() (Expr, error) {
	t := p.tok()
	e, err := p.expr()
	if err != nil {
		return nil, err
	}
	if e.Type() != TNum {
		return nil, p.errAt(t, "hier wird eine Zahl gebraucht")
	}
	return e, nil
}

func (p *parser) strExpr() (Expr, error) {
	t := p.tok()
	e, err := p.expr()
	if err != nil {
		return nil, err
	}
	if e.Type() != TStr {
		return nil, p.errAt(t, "hier wird ein Text (in Anfuehrungszeichen) gebraucht")
	}
	return e, nil
}

func (p *parser) orExpr() (Expr, error) {
	l, err := p.andExpr()
	if err != nil {
		return nil, err
	}
	for p.isKw("OR") {
		t := p.tok()
		p.i++
		r, err := p.andExpr()
		if err != nil {
			return nil, err
		}
		if l.Type() != TNum || r.Type() != TNum {
			return nil, p.errAt(t, "OR geht nur mit Zahlen")
		}
		l = &BinExpr{Op: "OR", L: l, R: r}
	}
	return l, nil
}

func (p *parser) andExpr() (Expr, error) {
	l, err := p.notExpr()
	if err != nil {
		return nil, err
	}
	for p.isKw("AND") {
		t := p.tok()
		p.i++
		r, err := p.notExpr()
		if err != nil {
			return nil, err
		}
		if r.Type() != TNum {
			return nil, p.errAt(t, "rechts von AND muss eine Zahl stehen")
		}
		l = &BinExpr{Op: "AND", L: l, R: r}
	}
	return l, nil
}

func (p *parser) notExpr() (Expr, error) {
	if p.isKw("NOT") {
		t := p.tok()
		p.i++
		e, err := p.notExpr()
		if err != nil {
			return nil, err
		}
		if e.Type() != TNum {
			return nil, p.errAt(t, "NOT geht nur mit Zahlen")
		}
		return &UnExpr{Op: "NOT", E: e}, nil
	}
	return p.cmpExpr()
}

func (p *parser) cmpExpr() (Expr, error) {
	l, err := p.addExpr()
	if err != nil {
		return nil, err
	}
	t := p.tok()
	if t.Kind == TokOp {
		switch t.Text {
		case "=", "<", ">", "<=", ">=", "<>":
			p.i++
			r, err := p.addExpr()
			if err != nil {
				return nil, err
			}
			if l.Type() != r.Type() {
				return nil, p.errAt(t, "links und rechts vom Vergleich muss das Gleiche stehen (Zahl oder Text)")
			}
			return &BinExpr{Op: t.Text, L: l, R: r}, nil
		}
	}
	return l, nil
}

func (p *parser) addExpr() (Expr, error) {
	l, err := p.mulExpr()
	if err != nil {
		return nil, err
	}
	for p.is("+") || p.is("-") {
		t := p.tok()
		p.i++
		r, err := p.mulExpr()
		if err != nil {
			return nil, err
		}
		if t.Text == "+" {
			if l.Type() != r.Type() {
				return nil, p.errAt(t, "Zahl und Text kann man nicht zusammenzaehlen")
			}
		} else if l.Type() != TNum || r.Type() != TNum {
			return nil, p.errAt(t, "Minus geht nur mit Zahlen")
		}
		l = &BinExpr{Op: t.Text, L: l, R: r}
	}
	return l, nil
}

func (p *parser) mulExpr() (Expr, error) {
	l, err := p.negExpr()
	if err != nil {
		return nil, err
	}
	for p.is("*") || p.is("/") {
		t := p.tok()
		p.i++
		r, err := p.negExpr()
		if err != nil {
			return nil, err
		}
		if l.Type() != TNum || r.Type() != TNum {
			return nil, p.errAt(t, "Mal und Geteilt gehen nur mit Zahlen")
		}
		l = &BinExpr{Op: t.Text, L: l, R: r}
	}
	return l, nil
}

func (p *parser) negExpr() (Expr, error) {
	if p.is("-") {
		t := p.tok()
		p.i++
		e, err := p.negExpr()
		if err != nil {
			return nil, err
		}
		if e.Type() != TNum {
			return nil, p.errAt(t, "Minus geht nur mit Zahlen")
		}
		return &UnExpr{Op: "-", E: e}, nil
	}
	return p.powExpr()
}

func (p *parser) powExpr() (Expr, error) {
	l, err := p.applyExpr()
	if err != nil {
		return nil, err
	}
	if p.is("^") {
		t := p.tok()
		p.i++
		r, err := p.negExpr()
		if err != nil {
			return nil, err
		}
		if l.Type() != TNum || r.Type() != TNum {
			return nil, p.errAt(t, "Hoch geht nur mit Zahlen")
		}
		return &BinExpr{Op: "^", L: l, R: r}, nil
	}
	return l, nil
}

// unary functions and their argument/result types.
var numFuncs = map[string]bool{ // number -> number
	"SIN": true, "COS": true, "TAN": true, "ASN": true, "ACS": true,
	"ATN": true, "LN": true, "EXP": true, "INT": true, "SQR": true,
	"SGN": true, "ABS": true,
}

// funcArg parses the argument of a unary function: it binds tighter
// than every operator (INT 2^2 is (INT 2)^2, like the original), but a
// leading minus is allowed (ABS -5).
func (p *parser) funcArg() (Expr, error) {
	if p.is("-") {
		t := p.tok()
		p.i++
		e, err := p.funcArg()
		if err != nil {
			return nil, err
		}
		if e.Type() != TNum {
			return nil, p.errAt(t, "Minus geht nur mit Zahlen")
		}
		return &UnExpr{Op: "-", E: e}, nil
	}
	return p.applyExpr()
}

func (p *parser) applyExpr() (Expr, error) {
	t := p.tok()
	if t.Kind == TokKeyword {
		switch {
		case numFuncs[t.Text]:
			p.i++
			e, err := p.funcArg()
			if err != nil {
				return nil, err
			}
			if e.Type() != TNum {
				return nil, p.errAt(t, t.Text+" braucht eine Zahl")
			}
			return &CallExpr{Fn: t.Text, Args: []Expr{e}}, nil
		case t.Text == "VAL" || t.Text == "LEN" || t.Text == "CODE":
			p.i++
			e, err := p.applyExpr()
			if err != nil {
				return nil, err
			}
			if e.Type() != TStr {
				return nil, p.errAt(t, t.Text+" braucht einen Text")
			}
			return &CallExpr{Fn: t.Text, Args: []Expr{e}}, nil
		case t.Text == "STR$" || t.Text == "CHR$":
			p.i++
			e, err := p.funcArg()
			if err != nil {
				return nil, err
			}
			if e.Type() != TNum {
				return nil, p.errAt(t, t.Text+" braucht eine Zahl")
			}
			return &CallExpr{Fn: t.Text, Args: []Expr{e}}, nil
		case t.Text == "RND" || t.Text == "PI" || t.Text == "INKEY$":
			p.i++
			return &CallExpr{Fn: t.Text}, nil
		case t.Text == "BIN":
			p.i++
			n := p.tok()
			if n.Kind != TokNumber || strings.ContainsAny(n.Text, ".eE23456789") {
				return nil, p.errHere("nach BIN kommen nur Nullen und Einsen")
			}
			p.i++
			var v float64
			for _, c := range n.Text {
				v = v*2 + float64(c-'0')
			}
			return &NumLit{V: v}, nil
		case t.Text == "SCREEN$" || t.Text == "ATTR" || t.Text == "POINT":
			p.i++
			if err := p.expect("(", "eine Klammer auf ("); err != nil {
				return nil, err
			}
			a, b, err := p.twoNumArgs()
			if err != nil {
				return nil, err
			}
			if err := p.expect(")", "die Klammer zu )"); err != nil {
				return nil, err
			}
			return &CallExpr{Fn: t.Text, Args: []Expr{a, b}}, nil
		}
		if unsupported[t.Text] {
			return nil, p.errAt(t, fmt.Sprintf("%s kennt Speccy-Go nicht", t.Text))
		}
		return nil, p.errAt(t, fmt.Sprintf("%s kann hier nicht stehen", t.Text))
	}
	return p.atom()
}

func (p *parser) atom() (Expr, error) {
	t := p.tok()
	switch t.Kind {
	case TokNumber:
		p.i++
		return &NumLit{V: t.Num}, nil
	case TokString:
		p.i++
		return &StrLit{S: t.Text}, nil
	case TokIdent:
		p.i++
		if !p.is("(") {
			return &VarExpr{Name: t.Text, Str: t.Str}, nil
		}
		p.i++
		// slice with open start: v$( TO x)
		if p.acceptKw("TO") {
			if !t.Str {
				return nil, p.errAt(t, "nur Texte (mit $) kann man zerschneiden")
			}
			var to Expr
			if !p.is(")") {
				e, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				to = e
			}
			if err := p.expect(")", "die Klammer zu )"); err != nil {
				return nil, err
			}
			return &SliceExpr{Name: t.Text, To: to}, nil
		}
		first, err := p.numExpr()
		if err != nil {
			return nil, err
		}
		if p.acceptKw("TO") {
			if !t.Str {
				return nil, p.errAt(t, "nur Texte (mit $) kann man zerschneiden")
			}
			var to Expr
			if !p.is(")") {
				e, err := p.numExpr()
				if err != nil {
					return nil, err
				}
				to = e
			}
			if err := p.expect(")", "die Klammer zu )"); err != nil {
				return nil, err
			}
			return &SliceExpr{Name: t.Text, From: first, To: to}, nil
		}
		args := []Expr{first}
		for p.accept(",") {
			e, err := p.numExpr()
			if err != nil {
				return nil, err
			}
			args = append(args, e)
		}
		if err := p.expect(")", "die Klammer zu )"); err != nil {
			return nil, err
		}
		return &IndexExpr{Name: t.Text, Str: t.Str, Args: args}, nil
	}
	if p.is("(") {
		p.i++
		e, err := p.expr()
		if err != nil {
			return nil, err
		}
		if err := p.expect(")", "die Klammer zu )"); err != nil {
			return nil, err
		}
		return e, nil
	}
	if t.Kind == TokBad {
		return nil, p.errAt(t, fmt.Sprintf("das Zeichen %q versteht Speccy-Go nicht", t.Text))
	}
	return nil, p.errAt(t, "hier fehlt eine Zahl, ein Text oder eine Variable")
}
