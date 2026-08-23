// Package gogen transpiles the BASIC AST to a Go program that runs
// against the zxrt runtime. Control flow (GOTO, GOSUB, FOR/NEXT, IF)
// becomes a flat statement list driven by a program counter, so
// arbitrary jumps map onto plain Go.
package gogen

import (
	"fmt"
	"sort"
	"strconv"
	"strings"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/basic"
)

// Options configures one generation.
type Options struct {
	// Direct is an optional list of statements to run as "line 0"
	// (the shell's direct mode). Falling off its end stops the program.
	Direct []basic.Stmt
	// StartLine starts execution at the first line >= StartLine (RUN 100).
	StartLine int
	// ModulePath is the import path of the runtime ("speccyrun" in the
	// generated module).
	ModulePath string
}

type flatStmt struct {
	line     int
	stmtNo   int // 1-based within the line
	s        basic.Stmt
	nextLine int // pc of the first statement of the next line (or total)
}

type gen struct {
	flat      []flatStmt
	lineIdx   map[int]int
	progLines []int

	numVars map[string]bool
	strVars map[string]bool
	numArrs map[string]bool
	strArrs map[string]bool
	forVars map[string]bool

	data    []basic.DataValue
	dataLns []int

	b   strings.Builder
	err error
}

// Generate produces the Go source of the transpiled program.
func Generate(lines []*basic.Line, opt Options) (string, error) {
	g := &gen{
		lineIdx: map[int]int{},
		numVars: map[string]bool{}, strVars: map[string]bool{},
		numArrs: map[string]bool{}, strArrs: map[string]bool{},
		forVars: map[string]bool{},
	}
	if opt.ModulePath == "" {
		opt.ModulePath = "speccyrun"
	}

	sorted := append([]*basic.Line{}, lines...)
	sort.Slice(sorted, func(i, j int) bool { return sorted[i].Num < sorted[j].Num })

	// Flatten, direct line first.
	if opt.Direct != nil {
		g.flattenLine(0, opt.Direct)
	}
	for _, l := range sorted {
		g.lineIdx[l.Num] = len(g.flat)
		g.progLines = append(g.progLines, l.Num)
		g.flattenLine(l.Num, l.Stmts)
	}
	total := len(g.flat)
	// nextLine backfill: statements know the pc where their line ends.
	for i := range g.flat {
		g.flat[i].nextLine = total
	}
	for i := 0; i < len(g.flat); i++ {
		lineNo := g.flat[i].line
		j := i
		for j < len(g.flat) && g.flat[j].line == lineNo {
			j++
		}
		next := total
		if j < len(g.flat) && lineNo != 0 {
			next = j
		}
		for k := i; k < j; k++ {
			g.flat[k].nextLine = next
		}
		i = j - 1
	}

	// Scan for variables and DATA.
	for _, f := range g.flat {
		g.scanStmt(f.s)
	}
	if g.err != nil {
		return "", g.err
	}

	start := 0
	if opt.Direct == nil {
		start = total
		for _, l := range g.progLines {
			if l >= opt.StartLine {
				start = g.lineIdx[l]
				break
			}
		}
	}

	g.emitProgram(opt, start, total)
	if g.err != nil {
		return "", g.err
	}
	return g.b.String(), nil
}

func (g *gen) flattenLine(num int, stmts []basic.Stmt) {
	no := 0
	var walk func(list []basic.Stmt)
	walk = func(list []basic.Stmt) {
		for _, s := range list {
			no++
			g.flat = append(g.flat, flatStmt{line: num, stmtNo: no, s: s})
			if ifs, ok := s.(*basic.IfStmt); ok {
				walk(ifs.Then)
			}
		}
	}
	walk(stmts)
}

// ---------- variable / data scanning ----------

func (g *gen) scanStmt(s basic.Stmt) {
	switch x := s.(type) {
	case *basic.LetStmt:
		g.scanRef(x.Target)
		g.scanExpr(x.Value)
	case *basic.PrintStmt:
		for _, it := range x.Items {
			g.scanItem(it)
		}
	case *basic.InputStmt:
		for _, it := range x.Items {
			if it.Var != nil {
				g.scanRef(it.Var)
			} else {
				g.scanItem(it.Prompt)
			}
		}
	case *basic.IfStmt:
		g.scanExpr(x.Cond) // Then statements are flattened separately
	case *basic.ForStmt:
		g.numVars[x.Var] = true
		g.forVars[x.Var] = true
		g.scanExpr(x.From)
		g.scanExpr(x.To)
		if x.Step != nil {
			g.scanExpr(x.Step)
		}
	case *basic.NextStmt:
		g.numVars[x.Var] = true
		g.forVars[x.Var] = true
	case *basic.GotoStmt:
		g.scanExpr(x.Target)
	case *basic.GosubStmt:
		g.scanExpr(x.Target)
	case *basic.ReturnStmt:
	case *basic.RunStmt:
		if x.Start != nil {
			g.scanExpr(x.Start)
		}
	case *basic.BorderStmt:
		g.scanExpr(x.E)
	case *basic.ColorStmt:
		g.scanExpr(x.E)
	case *basic.PlotStmt:
		g.scanColors(x.Colors)
		g.scanExpr(x.X)
		g.scanExpr(x.Y)
	case *basic.DrawStmt:
		g.scanColors(x.Colors)
		g.scanExpr(x.X)
		g.scanExpr(x.Y)
		if x.Angle != nil {
			g.scanExpr(x.Angle)
		}
	case *basic.CircleStmt:
		g.scanColors(x.Colors)
		g.scanExpr(x.X)
		g.scanExpr(x.Y)
		g.scanExpr(x.R)
	case *basic.PauseStmt:
		g.scanExpr(x.E)
	case *basic.BeepStmt:
		g.scanExpr(x.Dur)
		g.scanExpr(x.Pitch)
	case *basic.RandomizeStmt:
		if x.E != nil {
			g.scanExpr(x.E)
		}
	case *basic.DimStmt:
		if x.Str {
			g.strArrs[x.Name] = true
		} else {
			g.numArrs[x.Name] = true
		}
		for _, d := range x.Dims {
			g.scanExpr(d)
		}
	case *basic.ReadStmt:
		for _, t := range x.Targets {
			g.scanRef(t)
		}
	case *basic.DataStmt:
		// values collected in emit order below
	case *basic.RestoreStmt:
		if x.Line != nil {
			g.scanExpr(x.Line)
		}
	}
}

func (g *gen) scanColors(cs []*basic.ItemColor) {
	for _, c := range cs {
		g.scanExpr(c.E)
	}
}

func (g *gen) scanItem(it basic.PrintItem) {
	switch x := it.(type) {
	case *basic.ItemExpr:
		g.scanExpr(x.E)
	case *basic.ItemAt:
		g.scanExpr(x.Y)
		g.scanExpr(x.X)
	case *basic.ItemTab:
		g.scanExpr(x.N)
	case *basic.ItemColor:
		g.scanExpr(x.E)
	}
}

func (g *gen) scanRef(r *basic.VarRef) {
	if len(r.Indices) > 0 {
		if r.Str {
			// Array if DIMed somewhere, else single-char slice assign.
			// Decided in emit; make sure the scalar exists too.
			g.strVars[r.Name] = true
		} else {
			g.numArrs[r.Name] = true
		}
	} else if r.Str {
		g.strVars[r.Name] = true
	} else {
		g.numVars[r.Name] = true
	}
	for _, e := range r.Indices {
		g.scanExpr(e)
	}
	if r.SliceFrom != nil {
		g.scanExpr(r.SliceFrom)
	}
	if r.SliceTo != nil {
		g.scanExpr(r.SliceTo)
	}
}

func (g *gen) scanExpr(e basic.Expr) {
	switch x := e.(type) {
	case *basic.VarExpr:
		if x.Str {
			g.strVars[x.Name] = true
		} else {
			g.numVars[x.Name] = true
		}
	case *basic.IndexExpr:
		if x.Str {
			if g.strArrs[x.Name] {
				// array
			} else {
				g.strVars[x.Name] = true
			}
		} else {
			g.numArrs[x.Name] = true
		}
		for _, a := range x.Args {
			g.scanExpr(a)
		}
	case *basic.SliceExpr:
		g.strVars[x.Name] = true
		if x.From != nil {
			g.scanExpr(x.From)
		}
		if x.To != nil {
			g.scanExpr(x.To)
		}
	case *basic.BinExpr:
		g.scanExpr(x.L)
		g.scanExpr(x.R)
	case *basic.UnExpr:
		g.scanExpr(x.E)
	case *basic.CallExpr:
		for _, a := range x.Args {
			g.scanExpr(a)
		}
	}
}

// ---------- emitting ----------

func sortedKeys(m map[string]bool) []string {
	out := make([]string, 0, len(m))
	for k := range m {
		out = append(out, k)
	}
	sort.Strings(out)
	return out
}

func (g *gen) pf(format string, args ...any) {
	fmt.Fprintf(&g.b, format, args...)
}

func (g *gen) emitProgram(opt Options, start, total int) {
	// Collect DATA values in program order.
	for _, f := range g.flat {
		if d, ok := f.s.(*basic.DataStmt); ok {
			for _, v := range d.Values {
				g.data = append(g.data, v)
				g.dataLns = append(g.dataLns, f.line)
			}
		}
	}

	g.pf("// Von Speccy-Go aus BASIC erzeugt. Nicht von Hand aendern.\n")
	g.pf("package main\n\nimport %q\n\n", opt.ModulePath+"/zxrt")
	g.pf("func main() { zxrt.Main(program) }\n\n")
	g.pf("func program(rt *zxrt.RT) {\n")

	for _, n := range sortedKeys(g.numVars) {
		g.pf("\t%s := rt.LoadNum(%q)\n", nv(n), n)
	}
	for _, n := range sortedKeys(g.strVars) {
		g.pf("\t%s := rt.LoadStr(%q)\n", sv(n), n)
	}
	for _, n := range sortedKeys(g.numArrs) {
		g.pf("\t%s := rt.LoadNumArr(%q)\n", na(n), n)
	}
	for _, n := range sortedKeys(g.strArrs) {
		g.pf("\t%s := rt.LoadStrArr(%q)\n", sa(n), n)
	}
	for _, n := range sortedKeys(g.forVars) {
		g.pf("\tvar %s_lim, %s_stp float64\n", nv(n), nv(n))
		g.pf("\t_, _ = %s_lim, %s_stp\n", nv(n), nv(n))
	}
	g.pf("\tvar ret []int\n\t_ = ret\n")
	g.pf("\tprogLines := %s\n\t_ = progLines\n", intSlice(g.progLines))
	g.pf("\tlineIdx := map[int]int{")
	for _, l := range g.progLines {
		g.pf("%d: %d, ", l, g.lineIdx[l])
	}
	g.pf("}\n\t_ = lineIdx\n")
	g.pf("\tdataVals := []zxrt.DV{")
	for i, v := range g.data {
		if v.IsStr {
			g.pf("{Line: %d, IsStr: true, S: %q}, ", g.dataLns[i], v.S)
		} else {
			g.pf("{Line: %d, N: %s}, ", g.dataLns[i], numLit(v.N))
		}
	}
	g.pf("}\n\tdataIdx := 0\n\t_, _ = dataVals, dataIdx\n")

	// Persist variables even when the program stops with an error.
	g.pf("\tdefer func() {\n")
	for _, n := range sortedKeys(g.numVars) {
		g.pf("\t\trt.SaveNum(%q, %s)\n", n, nv(n))
	}
	for _, n := range sortedKeys(g.strVars) {
		g.pf("\t\trt.SaveStr(%q, %s)\n", n, sv(n))
	}
	for _, n := range sortedKeys(g.numArrs) {
		g.pf("\t\trt.SaveNumArr(%q, %s)\n", n, na(n))
	}
	for _, n := range sortedKeys(g.strArrs) {
		g.pf("\t\trt.SaveStrArr(%q, %s)\n", n, sa(n))
	}
	g.pf("\t}()\n")

	g.pf("\tpc := %d\n", start)
	g.pf("\tfor pc >= 0 && pc < %d {\n", total)
	g.pf("\t\tswitch pc {\n")
	for i, f := range g.flat {
		g.pf("\t\tcase %d: // Zeile %d:%d\n", i, f.line, f.stmtNo)
		g.pf("\t\t\trt.Stmt(%d, %d)\n", f.line, f.stmtNo)
		g.emitStmt(i, f)
		if g.err != nil {
			return
		}
	}
	g.pf("\t\tdefault:\n\t\t\tpc = -1\n")
	g.pf("\t\t}\n\t}\n}\n")
}

func intSlice(xs []int) string {
	parts := make([]string, len(xs))
	for i, x := range xs {
		parts[i] = strconv.Itoa(x)
	}
	return "[]int{" + strings.Join(parts, ", ") + "}"
}

func nv(name string) string { return "nv_" + name }
func sv(name string) string { return "sv_" + name }
func na(name string) string { return "na_" + name }
func sa(name string) string { return "sa_" + name }

func numLit(f float64) string {
	return "float64(" + strconv.FormatFloat(f, 'g', -1, 64) + ")"
}

// resetVarsCode reinitialises every local (RUN / CLEAR).
func (g *gen) resetVarsCode(indent string) string {
	var sb strings.Builder
	for _, n := range sortedKeys(g.numVars) {
		fmt.Fprintf(&sb, "%s%s = 0\n", indent, nv(n))
	}
	for _, n := range sortedKeys(g.strVars) {
		fmt.Fprintf(&sb, "%s%s = \"\"\n", indent, sv(n))
	}
	for _, n := range sortedKeys(g.numArrs) {
		fmt.Fprintf(&sb, "%s%s = nil\n", indent, na(n))
	}
	for _, n := range sortedKeys(g.strArrs) {
		fmt.Fprintf(&sb, "%s%s = nil\n", indent, sa(n))
	}
	return sb.String()
}

// gotoCode emits the jump for a (possibly computed) line target.
func (g *gen) gotoCode(expr string) string {
	return fmt.Sprintf(
		"if l := zxrt.ResolveLine(progLines, %s); l < 0 { pc = %d } else { pc = lineIdx[l] }\n\t\t\tcontinue\n",
		expr, len(g.flat))
}

func (g *gen) emitStmt(idx int, f flatStmt) {
	next := idx + 1
	// The direct line ("line 0") ends the program when it runs out —
	// execution never falls through into the stored program.
	if f.line == 0 && (next >= len(g.flat) || g.flat[next].line != 0) {
		next = len(g.flat)
	}
	end := func() { g.pf("\t\t\tpc = %d\n", next) }
	switch x := f.s.(type) {
	case *basic.RemStmt, *basic.DataStmt:
		end()
	case *basic.LetStmt:
		g.emitAssign(x.Target, g.expr(x.Value))
		end()
	case *basic.PrintStmt:
		g.pf("\t\t\trt.Print(%s)\n", g.printArgs(x.Items))
		end()
	case *basic.InputStmt:
		g.pf("\t\t\trt.InputBegin()\n")
		for _, it := range x.Items {
			if it.Var != nil {
				call := "rt.InputNum()"
				if it.Var.Str {
					call = "rt.InputStr()"
				}
				g.emitAssign(it.Var, call)
				continue
			}
			g.pf("\t\t\trt.InputPrompt(%s)\n", g.printArgs([]basic.PrintItem{it.Prompt}))
		}
		g.pf("\t\t\trt.InputEnd()\n")
		end()
	case *basic.IfStmt:
		g.pf("\t\t\tif (%s) == 0 {\n\t\t\t\tpc = %d\n\t\t\t\tcontinue\n\t\t\t}\n", g.expr(x.Cond), f.nextLine)
		end()
	case *basic.ForStmt:
		step := "float64(1)"
		if x.Step != nil {
			step = g.expr(x.Step)
		}
		v := nv(x.Var)
		g.pf("\t\t\t%s = %s\n", v, g.expr(x.From))
		g.pf("\t\t\t%s_lim = %s\n", v, g.expr(x.To))
		g.pf("\t\t\t%s_stp = %s\n", v, step)
		after := g.findNextAfter(idx, x.Var)
		g.pf("\t\t\tif (%s-%s_lim)*zxrt.Sgn(%s_stp) > 0 {\n", v, v, v)
		if after < 0 {
			g.pf("\t\t\t\tzxrt.Rep(\"I\")\n")
		} else {
			g.pf("\t\t\t\tpc = %d\n\t\t\t\tcontinue\n", after)
		}
		g.pf("\t\t\t}\n")
		end()
	case *basic.NextStmt:
		v := nv(x.Var)
		after := g.findForBefore(idx, x.Var)
		if after < 0 {
			g.pf("\t\t\tzxrt.Rep(\"1\")\n")
			end()
			return
		}
		g.pf("\t\t\t%s += %s_stp\n", v, v)
		g.pf("\t\t\tif (%s-%s_lim)*zxrt.Sgn(%s_stp) <= 0 {\n\t\t\t\tpc = %d\n\t\t\t\tcontinue\n\t\t\t}\n",
			v, v, v, after)
		end()
	case *basic.GotoStmt:
		g.pf("\t\t\t%s", g.gotoCode(g.expr(x.Target)))
	case *basic.GosubStmt:
		g.pf("\t\t\tret = append(ret, %d)\n", next)
		g.pf("\t\t\t%s", g.gotoCode(g.expr(x.Target)))
	case *basic.ReturnStmt:
		g.pf("\t\t\tif len(ret) == 0 {\n\t\t\t\tzxrt.Rep(\"7\")\n\t\t\t}\n")
		g.pf("\t\t\tpc = ret[len(ret)-1]\n\t\t\tret = ret[:len(ret)-1]\n\t\t\tcontinue\n")
	case *basic.ClsStmt:
		g.pf("\t\t\trt.Cls()\n")
		end()
	case *basic.ClearStmt:
		g.pf("\t\t\trt.ClearCmd()\n")
		g.pf("%s", g.resetVarsCode("\t\t\t"))
		end()
	case *basic.StopStmt:
		g.pf("\t\t\tzxrt.Rep(\"9\")\n")
	case *basic.RunStmt:
		g.pf("\t\t\trt.ClearVars()\n")
		g.pf("%s", g.resetVarsCode("\t\t\t"))
		g.pf("\t\t\trt.Cls()\n")
		target := "float64(0)"
		if x.Start != nil {
			target = g.expr(x.Start)
		}
		g.pf("\t\t\t%s", g.gotoCode(target))
	case *basic.BorderStmt:
		g.pf("\t\t\trt.Border(%s)\n", g.expr(x.E))
		end()
	case *basic.ColorStmt:
		g.pf("\t\t\trt.SetColor(%q, %s, true)\n", x.Kind, g.expr(x.E))
		end()
	case *basic.PlotStmt:
		g.emitColors(x.Colors)
		g.pf("\t\t\trt.Plot(%s, %s)\n", g.expr(x.X), g.expr(x.Y))
		end()
	case *basic.DrawStmt:
		g.emitColors(x.Colors)
		if x.Angle != nil {
			g.pf("\t\t\trt.DrawArc(%s, %s, %s)\n", g.expr(x.X), g.expr(x.Y), g.expr(x.Angle))
		} else {
			g.pf("\t\t\trt.Draw(%s, %s)\n", g.expr(x.X), g.expr(x.Y))
		}
		end()
	case *basic.CircleStmt:
		g.emitColors(x.Colors)
		g.pf("\t\t\trt.Circle(%s, %s, %s)\n", g.expr(x.X), g.expr(x.Y), g.expr(x.R))
		end()
	case *basic.PauseStmt:
		g.pf("\t\t\trt.Pause(%s)\n", g.expr(x.E))
		end()
	case *basic.BeepStmt:
		g.pf("\t\t\trt.Beep(%s, %s)\n", g.expr(x.Dur), g.expr(x.Pitch))
		end()
	case *basic.RandomizeStmt:
		if x.E != nil {
			g.pf("\t\t\trt.Randomize(true, %s)\n", g.expr(x.E))
		} else {
			g.pf("\t\t\trt.Randomize(false, 0)\n")
		}
		end()
	case *basic.DimStmt:
		args := make([]string, len(x.Dims))
		for i, d := range x.Dims {
			args[i] = g.expr(d)
		}
		if x.Str {
			g.pf("\t\t\t%s = zxrt.NewStrArr(%s)\n", sa(x.Name), strings.Join(args, ", "))
		} else {
			g.pf("\t\t\t%s = zxrt.NewNumArr(%s)\n", na(x.Name), strings.Join(args, ", "))
		}
		end()
	case *basic.ReadStmt:
		for _, t := range x.Targets {
			call := "zxrt.ReadNum(&dataIdx, dataVals)"
			if t.Str {
				call = "zxrt.ReadStr(&dataIdx, dataVals)"
			}
			g.emitAssign(t, call)
		}
		end()
	case *basic.RestoreStmt:
		if x.Line == nil {
			g.pf("\t\t\tdataIdx = 0\n")
		} else {
			g.pf("\t\t\tdataIdx = zxrt.RestoreIdx(dataVals, %s)\n", g.expr(x.Line))
		}
		end()
	default:
		g.err = fmt.Errorf("Zeile %d: dieser Befehl geht nur direkt", f.line)
	}
}

func (g *gen) emitColors(cs []*basic.ItemColor) {
	for _, c := range cs {
		g.pf("\t\t\trt.SetColor(%q, %s, false)\n", c.Kind, g.expr(c.E))
	}
}

// emitAssign generates target = valueExpr.
func (g *gen) emitAssign(r *basic.VarRef, val string) {
	switch {
	case r.HasSlice:
		from, hf := "0", "false"
		if r.SliceFrom != nil {
			from, hf = g.expr(r.SliceFrom), "true"
		}
		to, ht := "0", "false"
		if r.SliceTo != nil {
			to, ht = g.expr(r.SliceTo), "true"
		}
		g.pf("\t\t\t%s = zxrt.SliceAssign(%s, %s, %s, %s, %s, %s)\n",
			sv(r.Name), sv(r.Name), from, to, hf, ht, val)
	case len(r.Indices) > 0 && r.Str && !g.strArrs[r.Name]:
		// single-character assignment into a scalar string
		i := g.expr(r.Indices[0])
		g.pf("\t\t\t%s = zxrt.SliceAssign(%s, %s, %s, true, true, %s)\n",
			sv(r.Name), sv(r.Name), i, i, val)
	case len(r.Indices) > 0 && r.Str:
		g.pf("\t\t\t%s.Set(%s, %s)\n", sa(r.Name), val, g.exprList(r.Indices))
	case len(r.Indices) > 0:
		g.pf("\t\t\t%s.Set(%s, %s)\n", na(r.Name), val, g.exprList(r.Indices))
	case r.Str:
		g.pf("\t\t\t%s = %s\n", sv(r.Name), val)
	default:
		g.pf("\t\t\t%s = %s\n", nv(r.Name), val)
	}
}

func (g *gen) exprList(es []basic.Expr) string {
	parts := make([]string, len(es))
	for i, e := range es {
		parts[i] = g.expr(e)
	}
	return strings.Join(parts, ", ")
}

func (g *gen) findNextAfter(idx int, v string) int {
	for i := idx + 1; i < len(g.flat); i++ {
		if n, ok := g.flat[i].s.(*basic.NextStmt); ok && n.Var == v {
			return i + 1
		}
	}
	return -1
}

func (g *gen) findForBefore(idx int, v string) int {
	for i := idx - 1; i >= 0; i-- {
		if n, ok := g.flat[i].s.(*basic.ForStmt); ok && n.Var == v {
			return i + 1
		}
	}
	return -1
}

func (g *gen) printArgs(items []basic.PrintItem) string {
	var parts []string
	for _, it := range items {
		switch x := it.(type) {
		case *basic.ItemExpr:
			if x.E.Type() == basic.TStr {
				parts = append(parts, "zxrt.PStr("+g.expr(x.E)+")")
			} else {
				parts = append(parts, "zxrt.PNum("+g.expr(x.E)+")")
			}
		case *basic.ItemSep:
			parts = append(parts, fmt.Sprintf("zxrt.PSep(%d)", x.Sep))
		case *basic.ItemAt:
			parts = append(parts, "zxrt.PAt("+g.expr(x.Y)+", "+g.expr(x.X)+")")
		case *basic.ItemTab:
			parts = append(parts, "zxrt.PTab("+g.expr(x.N)+")")
		case *basic.ItemColor:
			parts = append(parts, fmt.Sprintf("zxrt.PColor(%q, %s)", x.Kind, g.expr(x.E)))
		}
	}
	return strings.Join(parts, ", ")
}

// ---------- expressions ----------

func (g *gen) expr(e basic.Expr) string {
	switch x := e.(type) {
	case *basic.NumLit:
		return numLit(x.V)
	case *basic.StrLit:
		return strconv.Quote(x.S)
	case *basic.VarExpr:
		if x.Str {
			return sv(x.Name)
		}
		return nv(x.Name)
	case *basic.IndexExpr:
		if x.Str {
			if g.strArrs[x.Name] {
				return sa(x.Name) + ".Get(" + g.exprList(x.Args) + ")"
			}
			return "zxrt.Idx1(" + sv(x.Name) + ", " + g.expr(x.Args[0]) + ")"
		}
		return na(x.Name) + ".Get(" + g.exprList(x.Args) + ")"
	case *basic.SliceExpr:
		from, hf := "0", "false"
		if x.From != nil {
			from, hf = g.expr(x.From), "true"
		}
		to, ht := "0", "false"
		if x.To != nil {
			to, ht = g.expr(x.To), "true"
		}
		return fmt.Sprintf("zxrt.Slice(%s, %s, %s, %s, %s)", sv(x.Name), from, to, hf, ht)
	case *basic.UnExpr:
		if x.Op == "-" {
			return "(-" + g.expr(x.E) + ")"
		}
		return "zxrt.NotN(" + g.expr(x.E) + ")"
	case *basic.BinExpr:
		l, r := g.expr(x.L), g.expr(x.R)
		isStr := x.L.Type() == basic.TStr
		switch x.Op {
		case "+":
			return "(" + l + " + " + r + ")"
		case "-":
			return "(" + l + " - " + r + ")"
		case "*":
			return "(" + l + " * " + r + ")"
		case "/":
			return "zxrt.Div(" + l + ", " + r + ")"
		case "^":
			return "zxrt.Pow(" + l + ", " + r + ")"
		case "=":
			return "zxrt.B2F(" + l + " == " + r + ")"
		case "<>":
			return "zxrt.B2F(" + l + " != " + r + ")"
		case "<":
			return "zxrt.B2F(" + l + " < " + r + ")"
		case ">":
			return "zxrt.B2F(" + l + " > " + r + ")"
		case "<=":
			return "zxrt.B2F(" + l + " <= " + r + ")"
		case ">=":
			return "zxrt.B2F(" + l + " >= " + r + ")"
		case "AND":
			if isStr {
				return "zxrt.AndS(" + l + ", " + r + ")"
			}
			return "zxrt.AndN(" + l + ", " + r + ")"
		case "OR":
			return "zxrt.OrN(" + l + ", " + r + ")"
		}
	case *basic.CallExpr:
		switch x.Fn {
		case "RND":
			return "rt.Rnd()"
		case "PI":
			return "float64(3.141592653589793)"
		case "INKEY$":
			return "rt.Inkey()"
		case "SCREEN$":
			return "rt.ScreenS(" + g.expr(x.Args[0]) + ", " + g.expr(x.Args[1]) + ")"
		case "ATTR":
			return "rt.AttrF(" + g.expr(x.Args[0]) + ", " + g.expr(x.Args[1]) + ")"
		case "POINT":
			return "rt.PointF(" + g.expr(x.Args[0]) + ", " + g.expr(x.Args[1]) + ")"
		}
		fn := map[string]string{
			"SIN": "zxrt.Sin", "COS": "zxrt.Cos", "TAN": "zxrt.Tan",
			"ASN": "zxrt.Asn", "ACS": "zxrt.Acs", "ATN": "zxrt.Atn",
			"LN": "zxrt.Ln", "EXP": "zxrt.Exp", "INT": "zxrt.IntF",
			"SQR": "zxrt.Sqr", "SGN": "zxrt.Sgn", "ABS": "zxrt.Abs",
			"VAL": "zxrt.Val", "LEN": "zxrt.LenF", "CODE": "zxrt.CodeF",
			"STR$": "zxrt.StrS", "CHR$": "zxrt.Chr",
		}[x.Fn]
		if fn == "" {
			g.err = fmt.Errorf("interne Luecke: Funktion %s", x.Fn)
			return "0"
		}
		return fn + "(" + g.expr(x.Args[0]) + ")"
	}
	g.err = fmt.Errorf("interne Luecke: unbekannter Ausdruck %T", e)
	return "0"
}
