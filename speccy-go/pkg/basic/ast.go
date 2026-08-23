package basic

// ---------- Expressions ----------

type Type int

const (
	TNum Type = iota
	TStr
)

type Expr interface {
	Type() Type
	exprNode()
}

type NumLit struct{ V float64 }
type StrLit struct{ S string }

// VarExpr is a scalar variable reference.
type VarExpr struct {
	Name string
	Str  bool
}

// IndexExpr is name(args...): an array element, or a single-character
// slice of a scalar string (decided by the code generator from DIM info).
type IndexExpr struct {
	Name string
	Str  bool
	Args []Expr
}

// SliceExpr is v$(from TO to); From/To may be nil for open ends.
type SliceExpr struct {
	Name     string
	From, To Expr
}

type BinExpr struct {
	Op   string // + - * / ^ = < > <= >= <> AND OR
	L, R Expr
}

type UnExpr struct {
	Op string // "-" or "NOT"
	E  Expr
}

// CallExpr is a built-in function application.
type CallExpr struct {
	Fn   string // canonical keyword, e.g. "SIN", "STR$", "SCREEN$"
	Args []Expr
}

func (*NumLit) exprNode()    {}
func (*StrLit) exprNode()    {}
func (*VarExpr) exprNode()   {}
func (*IndexExpr) exprNode() {}
func (*SliceExpr) exprNode() {}
func (*BinExpr) exprNode()   {}
func (*UnExpr) exprNode()    {}
func (*CallExpr) exprNode()  {}

func (*NumLit) Type() Type      { return TNum }
func (*StrLit) Type() Type      { return TStr }
func (e *VarExpr) Type() Type   { return boolType(e.Str) }
func (e *IndexExpr) Type() Type { return boolType(e.Str) }
func (*SliceExpr) Type() Type   { return TStr }
func (e *BinExpr) Type() Type {
	// s$+s$ concatenates; "s$ AND x" keeps the string (Spectrum semantics).
	if (e.Op == "+" || e.Op == "AND") && e.L.Type() == TStr {
		return TStr
	}
	return TNum // comparisons and arithmetic yield numbers
}
func (*UnExpr) Type() Type { return TNum }
func (e *CallExpr) Type() Type {
	switch e.Fn {
	case "STR$", "CHR$", "INKEY$", "SCREEN$", "VAL$":
		return TStr
	}
	return TNum
}

func boolType(isStr bool) Type {
	if isStr {
		return TStr
	}
	return TNum
}

// ---------- PRINT / INPUT items ----------

type PrintItem interface{ printItemNode() }

type ItemExpr struct{ E Expr }
type ItemSep struct{ Sep byte } // ';' ',' '\''
type ItemAt struct{ Y, X Expr }
type ItemTab struct{ N Expr }
type ItemColor struct {
	Kind string // INK PAPER BRIGHT FLASH INVERSE OVER
	E    Expr
}

func (*ItemExpr) printItemNode()  {}
func (*ItemSep) printItemNode()   {}
func (*ItemAt) printItemNode()    {}
func (*ItemTab) printItemNode()   {}
func (*ItemColor) printItemNode() {}

// InputItem is either a prompt item (any PrintItem) or a variable target.
type InputItem struct {
	Prompt PrintItem // nil if this is a variable
	Var    *VarRef
}

// VarRef is an assignable location.
type VarRef struct {
	Name    string
	Str     bool
	Indices []Expr // array element (or single-char slice for strings)
	// Slice-assignment a$(2 TO 5) = ...
	HasSlice           bool
	SliceFrom, SliceTo Expr
}

// ---------- Statements ----------

type Stmt interface{ stmtNode() }

type LetStmt struct {
	Target *VarRef
	Value  Expr
}
type PrintStmt struct {
	Items []PrintItem // separators included as ItemSep
}
type InputStmt struct{ Items []InputItem }
type IfStmt struct {
	Cond Expr
	Then []Stmt
}
type ForStmt struct {
	Var      string
	From, To Expr
	Step     Expr // nil = 1
}
type NextStmt struct{ Var string }
type GotoStmt struct{ Target Expr }
type GosubStmt struct{ Target Expr }
type ReturnStmt struct{}
type RemStmt struct{ Text string }
type ClsStmt struct{}
type ClearStmt struct{}
type StopStmt struct{}
type NewStmt struct{}
type RunStmt struct{ Start Expr } // nil = first line
type ListStmt struct{ Start Expr }
type SaveStmt struct{ Name Expr }
type LoadStmt struct{ Name Expr }
type CatStmt struct{}
type EraseStmt struct{ Name Expr }
type BorderStmt struct{ E Expr }
type ColorStmt struct {
	Kind string // INK PAPER BRIGHT FLASH INVERSE OVER
	E    Expr
}
type PlotStmt struct {
	Colors []*ItemColor
	X, Y   Expr
}
type DrawStmt struct {
	Colors []*ItemColor
	X, Y   Expr
	Angle  Expr // nil = straight line
}
type CircleStmt struct {
	Colors  []*ItemColor
	X, Y, R Expr
}
type PauseStmt struct{ E Expr }
type BeepStmt struct{ Dur, Pitch Expr }
type RandomizeStmt struct{ E Expr } // nil = randomize from time
type DimStmt struct {
	Name string
	Str  bool
	Dims []Expr
}
type ReadStmt struct{ Targets []*VarRef }
type DataStmt struct{ Values []DataValue }
type RestoreStmt struct{ Line Expr } // nil = first DATA

type DataValue struct {
	IsStr bool
	S     string
	N     float64
}

func (*LetStmt) stmtNode()       {}
func (*PrintStmt) stmtNode()     {}
func (*InputStmt) stmtNode()     {}
func (*IfStmt) stmtNode()        {}
func (*ForStmt) stmtNode()       {}
func (*NextStmt) stmtNode()      {}
func (*GotoStmt) stmtNode()      {}
func (*GosubStmt) stmtNode()     {}
func (*ReturnStmt) stmtNode()    {}
func (*RemStmt) stmtNode()       {}
func (*ClsStmt) stmtNode()       {}
func (*ClearStmt) stmtNode()     {}
func (*StopStmt) stmtNode()      {}
func (*NewStmt) stmtNode()       {}
func (*RunStmt) stmtNode()       {}
func (*ListStmt) stmtNode()      {}
func (*SaveStmt) stmtNode()      {}
func (*LoadStmt) stmtNode()      {}
func (*CatStmt) stmtNode()       {}
func (*EraseStmt) stmtNode()     {}
func (*BorderStmt) stmtNode()    {}
func (*ColorStmt) stmtNode()     {}
func (*PlotStmt) stmtNode()      {}
func (*DrawStmt) stmtNode()      {}
func (*CircleStmt) stmtNode()    {}
func (*PauseStmt) stmtNode()     {}
func (*BeepStmt) stmtNode()      {}
func (*RandomizeStmt) stmtNode() {}
func (*DimStmt) stmtNode()       {}
func (*ReadStmt) stmtNode()      {}
func (*DataStmt) stmtNode()      {}
func (*RestoreStmt) stmtNode()   {}

// Line is one numbered program line.
type Line struct {
	Num   int
	Stmts []Stmt
	Src   string // original text after the line number, trimmed
}
