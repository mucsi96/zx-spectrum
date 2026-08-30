// Package shell is the Speccy-Go environment: the 48K-style editor with
// its K/L/C/E/G cursor modes and one-press keywords, the auto-listing
// with syntax highlighting, direct commands, and the RUN pipeline that
// transpiles BASIC to Go, builds it and runs the result.
package shell

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/basic"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/gogen"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zxrt"
)

// Config wires the shell to its environment.
type Config struct {
	StoreDir string // ~/Speccy
	CacheDir string // ~/.cache/speccy-go
	// Screen is the screen the Display renders (terminal mode needs to
	// share it); nil creates a fresh one.
	Screen  *zx.Screen
	Display zx.Display
	Input   zx.Source
	Beeper  *zx.Beeper
	// ReopenInput is called after a child program ran (the shell hands
	// the keyboard to the child and takes it back afterwards).
	ReopenInput func() zx.Source
	// ChildEnv is extra environment for child programs
	// (e.g. SPECCY_DISPLAY=headless in tests).
	ChildEnv []string
}

type Shell struct {
	cfg     Config
	scr     *zx.Screen
	in      zx.Source
	rt      *zxrt.RT
	store   *Store
	builder *Builder

	dumpPath, varsPath, reportPath string

	edit    []rune
	cursor  int
	errPos  int
	errMsg  string
	caps    bool
	graph   bool
	ext     bool
	blink   int
	curLine int
	listTop int
	report  string
	quit    bool

	frameBuf  []byte
	flash     bool
	needFrame bool
}

func New(cfg Config) (*Shell, error) {
	store, err := NewStore(cfg.StoreDir)
	if err != nil {
		return nil, err
	}
	if err := os.MkdirAll(cfg.CacheDir, 0o755); err != nil {
		return nil, err
	}
	scr := cfg.Screen
	if scr == nil {
		scr = zx.NewScreen()
	}
	sh := &Shell{
		cfg:        cfg,
		scr:        scr,
		in:         cfg.Input,
		store:      store,
		builder:    NewBuilder(filepath.Join(cfg.CacheDir, "run")),
		dumpPath:   filepath.Join(cfg.CacheDir, "bildschirm.dump"),
		varsPath:   filepath.Join(cfg.CacheDir, "variablen.dat"),
		reportPath: filepath.Join(cfg.CacheDir, "report.txt"),
		errPos:     -1,
		frameBuf:   make([]byte, zx.FrameW*zx.FrameH*4),
	}
	sh.rt = zxrt.New(scr, cfg.Display, cfg.Input, cfg.Beeper, zxrt.NewVarStore())
	sh.store.LoadAutosave()
	if nums := sh.store.Nums(); len(nums) > 0 {
		sh.curLine = nums[0]
	}
	sh.boot()
	return sh, nil
}

// Screen exposes the screen for tests.
func (sh *Shell) Screen() *zx.Screen { return sh.scr }

// Store exposes the program store for tests.
func (sh *Shell) Store() *Store { return sh.store }

func (sh *Shell) boot() {
	sh.rt.Cls()
	sh.report = "© Speccy-Go BASIC"
	if sh.store.Len() > 0 {
		sh.renderListing()
	}
	sh.renderEditor()
}

// Run is the main loop; it returns when the user quits (F10).
func (sh *Shell) Run() {
	tick := time.NewTicker(20 * time.Millisecond)
	defer tick.Stop()
	frame := 0
	sh.present(true)
	for !sh.quit {
		select {
		case ev, ok := <-sh.in.Events():
			if !ok {
				return
			}
			sh.HandleEvent(ev)
		case <-tick.C:
			frame++
			if frame%16 == 0 {
				sh.blink++
				sh.flash = !sh.flash
				sh.renderEditor()
				sh.needFrame = true
			}
		}
		sh.present(false)
	}
}

func (sh *Shell) present(force bool) {
	if sh.scr.TakeDirty() || sh.needFrame || force {
		sh.scr.Render(sh.frameBuf, sh.flash)
		sh.cfg.Display.Present(sh.frameBuf)
		sh.needFrame = false
	}
}

func (sh *Shell) errBeep() {
	if sh.cfg.Beeper != nil {
		go sh.cfg.Beeper.Beep(0.08, -24)
	}
}

// ---------- key handling ----------

// cursorMode computes the mode of the flashing cursor, 48K rules:
// K at the start of a statement, L (or C with caps lock) elsewhere,
// E after CS+SS, G in graphics mode.
func (sh *Shell) cursorMode() zx.Mode {
	if sh.graph {
		return zx.ModeG
	}
	if sh.ext {
		return zx.ModeE
	}
	before := sh.edit[:sh.cursor]
	i := 0
	for i < len(before) && before[i] == ' ' {
		i++
	}
	for i < len(before) && before[i] >= '0' && before[i] <= '9' {
		i++
	}
	rest := before[i:]
	inQuotes := false
	lastColon := -1
	for j, r := range rest {
		if r == '"' {
			inQuotes = !inQuotes
		}
		if r == ':' && !inQuotes {
			lastColon = j
		}
	}
	if inQuotes {
		if sh.caps {
			return zx.ModeC
		}
		return zx.ModeL
	}
	tail := string(rest[lastColon+1:])
	trimmed := strings.TrimRight(tail, " ")
	if strings.TrimSpace(trimmed) == "" {
		return zx.ModeK
	}
	if strings.HasSuffix(strings.ToUpper(trimmed), "THEN") && len(tail) > len(trimmed) {
		return zx.ModeK
	}
	if sh.caps {
		return zx.ModeC
	}
	return zx.ModeL
}

// HandleEvent processes one key event (exported for tests).
func (sh *Shell) HandleEvent(ev zx.Event) {
	if !ev.Down {
		return
	}
	// CS+SS together: extended mode, like on the real thing.
	if ev.Key == zx.KNone {
		if ev.CS && ev.SS {
			sh.ext = !sh.ext
			sh.renderEditor()
		}
		return
	}
	mode := sh.cursorMode()
	act := zx.Resolve(ev, mode)
	if act.Type == zx.ActNone {
		return
	}
	if mode == zx.ModeE {
		sh.ext = false
	}
	if sh.report != "" {
		sh.report = ""
	}
	switch act.Type {
	case zx.ActQuit:
		sh.quit = true
		return
	case zx.ActText:
		sh.clearError()
		sh.insertText(act.Text, act.Word)
	case zx.ActDelete:
		sh.clearError()
		if sh.cursor > 0 {
			sh.edit = append(sh.edit[:sh.cursor-1], sh.edit[sh.cursor:]...)
			sh.cursor--
		}
	case zx.ActLeft:
		sh.clearError()
		if sh.cursor > 0 {
			sh.cursor--
		}
	case zx.ActRight:
		sh.clearError()
		if sh.cursor < len(sh.edit) {
			sh.cursor++
		}
	case zx.ActUp:
		sh.moveCurLine(-1)
	case zx.ActDown:
		sh.moveCurLine(1)
	case zx.ActEdit:
		if l := sh.store.Get(sh.curLine); l != nil {
			sh.clearError()
			sh.edit = []rune(fmt.Sprintf("%d %s", l.Num, l.Src))
			sh.cursor = len(sh.edit)
		}
	case zx.ActCapsLock:
		sh.caps = !sh.caps
	case zx.ActGraphics:
		sh.graph = !sh.graph
	case zx.ActBreak:
		sh.clearError()
		sh.edit = nil
		sh.cursor = 0
	case zx.ActEnter:
		sh.processEnter()
	}
	sh.renderEditor()
}

func (sh *Shell) clearError() {
	sh.errPos = -1
	sh.errMsg = ""
}

func (sh *Shell) insertText(text string, word bool) {
	ins := []rune(text)
	if word {
		if sh.cursor > 0 && sh.edit[sh.cursor-1] != ' ' {
			ins = append([]rune{' '}, ins...)
		}
		ins = append(ins, ' ')
	}
	if len(sh.edit)+len(ins) > 400 {
		sh.errBeep()
		return
	}
	sh.edit = append(sh.edit[:sh.cursor], append(ins, sh.edit[sh.cursor:]...)...)
	sh.cursor += len(ins)
}

func (sh *Shell) moveCurLine(dir int) {
	nums := sh.store.Nums()
	if len(nums) == 0 {
		return
	}
	idx := 0
	for i, n := range nums {
		if n <= sh.curLine {
			idx = i
		}
	}
	idx += dir
	if idx < 0 {
		idx = 0
	}
	if idx >= len(nums) {
		idx = len(nums) - 1
	}
	sh.curLine = nums[idx]
	sh.renderListing()
}

// ---------- editor rendering (lower screen) ----------

func (sh *Shell) renderEditor() {
	attr := zx.MakeAttr(0, 7, false, false)
	sh.scr.ClearLines(zx.RowUpper, zx.Rows-1, attr)

	if sh.report != "" && len(sh.edit) == 0 {
		sh.putLower(zx.RowUpper, sh.report, inkPlain)
		return
	}

	// Build the display cells: edit text with the inline flashing cursor
	// (and the flashing "?" at a syntax error, like the original).
	type cell struct {
		r      rune
		paint  zx.Paint
		invert bool
	}
	var cells []cell
	curIdx := -1
	for i := 0; i <= len(sh.edit); i++ {
		if sh.errPos == i {
			cells = append(cells, cell{r: '?', paint: zx.Paint{Ink: 2, Paper: 7, Bright: 8, Flash: 8}, invert: sh.blink%2 == 0})
		}
		if sh.cursor == i {
			curIdx = len(cells)
			letter := rune(sh.cursorMode().Letter())
			cells = append(cells, cell{r: letter, paint: inkPlain, invert: sh.blink%2 == 0})
		}
		if i < len(sh.edit) {
			cells = append(cells, cell{r: sh.edit[i], paint: inkPlain})
		}
	}

	rows := 2
	if sh.errMsg != "" {
		rows = 1
	}
	max := rows * zx.Cols
	start := 0
	if len(cells) > max && curIdx >= 0 && curIdx >= max-1 {
		start = curIdx - (max - 8)
		if start < 0 {
			start = 0
		}
	}
	if len(cells)-start > max {
		cells = cells[start : start+max]
	} else {
		cells = cells[start:]
	}
	for i, c := range cells {
		row := zx.RowUpper + i/zx.Cols
		col := i % zx.Cols
		code, ok := zx.CodeFromRune(c.r)
		if !ok {
			code = '?'
		}
		sh.scr.PutChar(row, col, code, c.paint, false, c.invert)
	}
	if sh.errMsg != "" {
		sh.putLower(zx.Rows-1, "? "+sh.errMsg, zx.Paint{Ink: 2, Paper: 7, Bright: 8, Flash: 8})
	}
}

func (sh *Shell) putLower(row int, s string, paint zx.Paint) {
	col := 0
	for _, r := range s {
		if col >= zx.Cols {
			return
		}
		code, ok := zx.CodeFromRune(r)
		if !ok {
			code = '?'
		}
		sh.scr.PutChar(row, col, code, paint, false, false)
		col++
	}
}

// ---------- ENTER ----------

func (sh *Shell) processEnter() {
	src := string(sh.edit)
	if strings.TrimSpace(src) == "" {
		sh.edit = nil
		sh.cursor = 0
		return
	}
	// Leading line number?
	rs := sh.edit
	i := 0
	for i < len(rs) && rs[i] == ' ' {
		i++
	}
	numStart := i
	for i < len(rs) && rs[i] >= '0' && rs[i] <= '9' {
		i++
	}
	if i > numStart {
		num := 0
		for _, c := range rs[numStart:i] {
			num = num*10 + int(c-'0')
		}
		if num < 1 || num > 9999 {
			sh.errPos = numStart
			sh.errMsg = "Zeilennummern gehen von 1 bis 9999"
			sh.errBeep()
			return
		}
		rest := string(rs[i:])
		if strings.TrimSpace(rest) == "" {
			sh.store.Delete(num)
			sh.finishLineEntry(num)
			return
		}
		stmts, err := basic.ParseStmts(rest, false)
		if err != nil {
			sh.showSyntaxError(err, i)
			return
		}
		sh.store.Set(num, strings.TrimSpace(rest), stmts)
		sh.finishLineEntry(num)
		return
	}
	// Direct command.
	stmts, err := basic.ParseStmts(src, true)
	if err != nil {
		sh.showSyntaxError(err, 0)
		return
	}
	sh.edit = nil
	sh.cursor = 0
	sh.execDirect(stmts)
}

func (sh *Shell) finishLineEntry(num int) {
	sh.curLine = num
	sh.edit = nil
	sh.cursor = 0
	sh.clearError()
	sh.renderListing()
}

func (sh *Shell) showSyntaxError(err error, offset int) {
	if se, ok := err.(*basic.SyntaxError); ok {
		sh.errPos = offset + se.Pos
		if sh.errPos > len(sh.edit) {
			sh.errPos = len(sh.edit)
		}
		sh.errMsg = se.Msg
	} else {
		sh.errPos = 0
		sh.errMsg = err.Error()
	}
	sh.errBeep()
}

// ---------- direct commands ----------

var errNotNative = fmt.Errorf("nicht direkt ausfuehrbar")

func (sh *Shell) execDirect(stmts []basic.Stmt) {
	if err := sh.tryNative(stmts); err == nil {
		return
	} else if err != errNotNative {
		sh.report = err.Error()
		return
	}
	// Anything with variables, loops etc: transpile & run as "line 0".
	sh.runCompiled(stmts, 0, false, false)
}

// evalConst evaluates an expression for native direct execution.
func evalConst(e basic.Expr) (basic.Value, error) {
	v, err := basic.ConstEval(e)
	if err == nil {
		return v, nil
	}
	if ee, ok := err.(*basic.EvalError); ok {
		return v, fmt.Errorf("A %s: %s", zxrt.ReportText("A"), ee.Msg)
	}
	return v, errNotNative
}

// tryNative executes simple direct commands instantly (no compile).
func (sh *Shell) tryNative(stmts []basic.Stmt) error {
	type action func() error
	var acts []action
	for _, s := range stmts {
		switch x := s.(type) {
		case *basic.RemStmt:
			// nothing
		case *basic.ClsStmt:
			acts = append(acts, func() error { sh.rt.Cls(); return nil })
		case *basic.NewStmt:
			acts = append(acts, func() error {
				sh.store.New()
				os.Remove(sh.varsPath)
				sh.curLine = 0
				sh.listTop = 0
				sh.boot()
				return nil
			})
		case *basic.ClearStmt:
			acts = append(acts, func() error {
				os.Remove(sh.varsPath)
				sh.rt.Cls()
				return nil
			})
		case *basic.StopStmt:
			acts = append(acts, func() error {
				sh.report = "9 " + zxrt.ReportText("9") + ", 0:1"
				return nil
			})
		case *basic.CatStmt:
			acts = append(acts, func() error { sh.catalog(); return nil })
		case *basic.ListStmt:
			from := 0
			if x.Start != nil {
				v, err := evalConst(x.Start)
				if err != nil {
					return err
				}
				from = int(v.N)
			}
			acts = append(acts, func() error {
				if from > 0 {
					sh.curLine = from
				} else if nums := sh.store.Nums(); len(nums) > 0 {
					sh.curLine = nums[0]
				}
				sh.listTop = 0
				sh.renderListing()
				return nil
			})
		case *basic.SaveStmt:
			name, err := sh.constName(x.Name)
			if err != nil {
				return err
			}
			acts = append(acts, func() error {
				if err := sh.store.Save(name); err != nil {
					return sh.fileError(err)
				}
				sh.report = "Gespeichert: " + name
				return nil
			})
		case *basic.LoadStmt:
			name, err := sh.constName(x.Name)
			if err != nil {
				return err
			}
			acts = append(acts, func() error {
				if name == "" {
					sh.catalog()
					return nil
				}
				bad, err := sh.store.Load(name)
				if err != nil {
					return sh.fileError(err)
				}
				if nums := sh.store.Nums(); len(nums) > 0 {
					sh.curLine = nums[0]
				}
				sh.listTop = 0
				sh.renderListing()
				sh.report = "Geladen: " + name
				if bad > 0 {
					sh.report = fmt.Sprintf("Geladen: %s (%d Zeilen unverstanden)", name, bad)
				}
				return nil
			})
		case *basic.EraseStmt:
			name, err := sh.constName(x.Name)
			if err != nil {
				return err
			}
			acts = append(acts, func() error {
				if err := sh.store.Erase(name); err != nil {
					return sh.fileError(err)
				}
				sh.report = "In den Papierkorb: " + name
				return nil
			})
		case *basic.RunStmt:
			start := 0
			if x.Start != nil {
				v, err := evalConst(x.Start)
				if err != nil {
					return err
				}
				start = int(v.N)
			}
			acts = append(acts, func() error {
				sh.runCompiled(nil, start, true, true)
				return nil
			})
		case *basic.GotoStmt:
			v, err := evalConst(x.Target)
			if err != nil {
				return err
			}
			acts = append(acts, func() error {
				sh.runCompiled(nil, int(v.N), false, false)
				return nil
			})
		case *basic.BorderStmt:
			v, err := evalConst(x.E)
			if err != nil {
				return err
			}
			acts = append(acts, sh.guard(func() { sh.rt.Border(v.N) }))
		case *basic.ColorStmt:
			v, err := evalConst(x.E)
			if err != nil {
				return err
			}
			kind := x.Kind
			acts = append(acts, sh.guard(func() { sh.rt.SetColor(kind, v.N, true) }))
		case *basic.PauseStmt:
			v, err := evalConst(x.E)
			if err != nil {
				return err
			}
			acts = append(acts, sh.guard(func() { sh.rt.Pause(v.N) }))
		case *basic.BeepStmt:
			d, err := evalConst(x.Dur)
			if err != nil {
				return err
			}
			p, err := evalConst(x.Pitch)
			if err != nil {
				return err
			}
			acts = append(acts, sh.guard(func() { sh.rt.Beep(d.N, p.N) }))
		case *basic.RandomizeStmt:
			if x.E != nil {
				if _, err := evalConst(x.E); err != nil {
					return err
				}
			}
			// The seed only matters inside a running program.
		case *basic.PlotStmt:
			args, err := sh.constColors(x.Colors)
			if err != nil {
				return err
			}
			xx, err := evalConst(x.X)
			if err != nil {
				return err
			}
			yy, err := evalConst(x.Y)
			if err != nil {
				return err
			}
			acts = append(acts, sh.guard(func() { args(); sh.rt.Plot(xx.N, yy.N) }))
		case *basic.DrawStmt:
			args, err := sh.constColors(x.Colors)
			if err != nil {
				return err
			}
			xx, err := evalConst(x.X)
			if err != nil {
				return err
			}
			yy, err := evalConst(x.Y)
			if err != nil {
				return err
			}
			var ang basic.Value
			hasAng := x.Angle != nil
			if hasAng {
				if ang, err = evalConst(x.Angle); err != nil {
					return err
				}
			}
			acts = append(acts, sh.guard(func() {
				args()
				if hasAng {
					sh.rt.DrawArc(xx.N, yy.N, ang.N)
				} else {
					sh.rt.Draw(xx.N, yy.N)
				}
			}))
		case *basic.CircleStmt:
			args, err := sh.constColors(x.Colors)
			if err != nil {
				return err
			}
			xx, err := evalConst(x.X)
			if err != nil {
				return err
			}
			yy, err := evalConst(x.Y)
			if err != nil {
				return err
			}
			rr, err := evalConst(x.R)
			if err != nil {
				return err
			}
			acts = append(acts, sh.guard(func() { args(); sh.rt.Circle(xx.N, yy.N, rr.N) }))
		case *basic.PrintStmt:
			items, err := sh.constPrintItems(x.Items)
			if err != nil {
				return err
			}
			acts = append(acts, sh.guard(func() { sh.rt.Print(items...) }))
		default:
			return errNotNative
		}
	}
	for _, a := range acts {
		if err := a(); err != nil {
			return err
		}
	}
	return nil
}

// guard turns runtime report panics (bad colour etc.) into report lines.
func (sh *Shell) guard(f func()) func() error {
	return func() (err error) {
		defer func() {
			if r := recover(); r != nil {
				if rep, ok := r.(*zxrt.Report); ok {
					err = fmt.Errorf("%s %s, 0:1", rep.Code, rep.Msg)
					return
				}
				panic(r)
			}
		}()
		sh.rt.Stmt(0, 1)
		f()
		return nil
	}
}

func (sh *Shell) constName(e basic.Expr) (string, error) {
	v, err := evalConst(e)
	if err != nil {
		return "", err
	}
	return v.S, nil
}

func (sh *Shell) fileError(err error) error {
	code := err.Error()
	if t := zxrt.ReportText(code); t != "" {
		return fmt.Errorf("%s %s", code, t)
	}
	return err
}

func (sh *Shell) constColors(cs []*basic.ItemColor) (func(), error) {
	type cv struct {
		kind string
		v    float64
	}
	var vals []cv
	for _, c := range cs {
		v, err := evalConst(c.E)
		if err != nil {
			return nil, err
		}
		vals = append(vals, cv{c.Kind, v.N})
	}
	return func() {
		for _, c := range vals {
			sh.rt.SetColor(c.kind, c.v, false)
		}
	}, nil
}

func (sh *Shell) constPrintItems(items []basic.PrintItem) ([]zxrt.PItem, error) {
	var out []zxrt.PItem
	for _, it := range items {
		switch x := it.(type) {
		case *basic.ItemExpr:
			v, err := evalConst(x.E)
			if err != nil {
				return nil, err
			}
			if v.IsStr {
				out = append(out, zxrt.PStr(v.S))
			} else {
				out = append(out, zxrt.PNum(v.N))
			}
		case *basic.ItemSep:
			out = append(out, zxrt.PSep(x.Sep))
		case *basic.ItemAt:
			y, err := evalConst(x.Y)
			if err != nil {
				return nil, err
			}
			xx, err := evalConst(x.X)
			if err != nil {
				return nil, err
			}
			out = append(out, zxrt.PAt(y.N, xx.N))
		case *basic.ItemTab:
			n, err := evalConst(x.N)
			if err != nil {
				return nil, err
			}
			out = append(out, zxrt.PTab(n.N))
		case *basic.ItemColor:
			v, err := evalConst(x.E)
			if err != nil {
				return nil, err
			}
			out = append(out, zxrt.PColor(x.Kind, v.N))
		}
	}
	return out, nil
}

func (sh *Shell) catalog() {
	names := sh.store.Cat()
	sh.rt.Print(zxrt.PStr("Programme:"))
	if len(names) == 0 {
		sh.rt.Print(zxrt.PStr("  (noch keine gespeichert)"))
	}
	for _, n := range names {
		sh.rt.Print(zxrt.PStr("  " + n))
	}
}

// ---------- RUN pipeline ----------

func (sh *Shell) runCompiled(direct []basic.Stmt, startLine int, clearVars, runCls bool) {
	src, err := gogen.Generate(sh.store.Sorted(), gogen.Options{
		Direct:    direct,
		StartLine: startLine,
	})
	if err != nil {
		sh.report = "C " + err.Error()
		return
	}
	if err := sh.rt.SaveDump(sh.dumpPath); err != nil {
		sh.report = "Fehler: " + err.Error()
		return
	}
	bin, err := sh.buildWithStripes(src)
	if err != nil {
		sh.report = err.Error()
		sh.renderEditor()
		return
	}

	env := append(os.Environ(),
		"SPECCY_DUMP="+sh.dumpPath,
		"SPECCY_VARS="+sh.varsPath,
		"SPECCY_REPORT="+sh.reportPath,
	)
	if clearVars {
		env = append(env, "SPECCY_CLEAR=1")
	}
	if runCls {
		env = append(env, "SPECCY_RUNCLS=1")
	}
	env = append(env, sh.cfg.ChildEnv...)
	cmd := exec.Command(bin)
	cmd.Env = env

	var runErr error
	if cr, ok := sh.in.(zx.ChildRunner); ok {
		// Terminal mode: the input source keeps the tty and forwards
		// keystrokes to the child through a pipe.
		runErr = cr.RunChild(cmd)
	} else {
		// Framebuffer mode: release the keyboard grab for the child,
		// take it back afterwards.
		sh.in.Close()
		runErr = cmd.Run()
		if sh.cfg.ReopenInput != nil {
			sh.in = sh.cfg.ReopenInput()
		}
	}
	sh.rt.In = sh.in
	sh.rt.LoadDump(sh.dumpPath)
	if rep, err := os.ReadFile(sh.reportPath); err == nil {
		sh.report = string(rep)
		os.Remove(sh.reportPath)
	} else if runErr != nil {
		sh.report = "Programm abgestuerzt: " + runErr.Error()
	} else {
		sh.report = ""
	}
	sh.drainInput()
	sh.renderEditor()
	sh.needFrame = true
}

func (sh *Shell) drainInput() {
	for {
		select {
		case <-sh.in.Events():
		default:
			return
		}
	}
}

type buildResult struct {
	bin string
	err error
}

// buildWithStripes runs `go build` while cycling tape-loading border
// stripes — the Spectrum way of saying "please wait".
func (sh *Shell) buildWithStripes(src string) (string, error) {
	done := make(chan buildResult, 1)
	go func() {
		bin, err := sh.builder.Build(src)
		done <- buildResult{bin, err}
	}()
	orig := sh.scr.Border()
	colors := []byte{1, 6, 2, 5} // blue/yellow like LOAD, red/cyan like headers
	i := 0
	tick := time.NewTicker(70 * time.Millisecond)
	defer tick.Stop()
	for {
		select {
		case r := <-done:
			sh.scr.SetBorder(orig)
			sh.present(true)
			return r.bin, r.err
		case <-tick.C:
			sh.scr.SetBorder(colors[i%len(colors)])
			i++
			sh.present(true)
		}
	}
}
