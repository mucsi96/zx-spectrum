package basic

import (
	"errors"
	"math"
	"math/rand"
	"strconv"
	"strings"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// Value is the result of constant evaluation.
type Value struct {
	IsStr bool
	S     string
	N     float64
}

// ErrNotConst marks expressions that need the real runtime (variables,
// INKEY$, screen reads). The shell then falls back to compiling.
var ErrNotConst = errors.New("nicht konstant")

// EvalError is a real evaluation error (bad argument etc.), reported to
// the user instead of falling back.
type EvalError struct{ Msg string }

func (e *EvalError) Error() string { return e.Msg }

// ConstEval evaluates an expression that contains no variables. It powers
// instant direct-mode commands like PRINT 2+3 or BORDER 5 without a
// compile round-trip.
func ConstEval(e Expr) (Value, error) {
	switch x := e.(type) {
	case *NumLit:
		return Value{N: x.V}, nil
	case *StrLit:
		return Value{IsStr: true, S: x.S}, nil
	case *VarExpr, *IndexExpr, *SliceExpr:
		return Value{}, ErrNotConst
	case *UnExpr:
		v, err := ConstEval(x.E)
		if err != nil {
			return Value{}, err
		}
		if x.Op == "-" {
			return Value{N: -v.N}, nil
		}
		if v.N == 0 {
			return Value{N: 1}, nil
		}
		return Value{N: 0}, nil
	case *BinExpr:
		l, err := ConstEval(x.L)
		if err != nil {
			return Value{}, err
		}
		r, err := ConstEval(x.R)
		if err != nil {
			return Value{}, err
		}
		return constBin(x.Op, l, r)
	case *CallExpr:
		return constCall(x)
	}
	return Value{}, ErrNotConst
}

func b2f(b bool) float64 {
	if b {
		return 1
	}
	return 0
}

func constBin(op string, l, r Value) (Value, error) {
	if l.IsStr {
		switch op {
		case "+":
			return Value{IsStr: true, S: l.S + r.S}, nil
		case "AND":
			if r.N != 0 {
				return l, nil
			}
			return Value{IsStr: true, S: ""}, nil
		case "=":
			return Value{N: b2f(l.S == r.S)}, nil
		case "<>":
			return Value{N: b2f(l.S != r.S)}, nil
		case "<":
			return Value{N: b2f(l.S < r.S)}, nil
		case ">":
			return Value{N: b2f(l.S > r.S)}, nil
		case "<=":
			return Value{N: b2f(l.S <= r.S)}, nil
		case ">=":
			return Value{N: b2f(l.S >= r.S)}, nil
		}
		return Value{}, ErrNotConst
	}
	switch op {
	case "+":
		return Value{N: l.N + r.N}, nil
	case "-":
		return Value{N: l.N - r.N}, nil
	case "*":
		return Value{N: l.N * r.N}, nil
	case "/":
		if r.N == 0 {
			return Value{}, &EvalError{Msg: "durch Null kann man nicht teilen"}
		}
		return Value{N: l.N / r.N}, nil
	case "^":
		return Value{N: math.Pow(l.N, r.N)}, nil
	case "=":
		return Value{N: b2f(l.N == r.N)}, nil
	case "<>":
		return Value{N: b2f(l.N != r.N)}, nil
	case "<":
		return Value{N: b2f(l.N < r.N)}, nil
	case ">":
		return Value{N: b2f(l.N > r.N)}, nil
	case "<=":
		return Value{N: b2f(l.N <= r.N)}, nil
	case ">=":
		return Value{N: b2f(l.N >= r.N)}, nil
	case "AND":
		if r.N != 0 {
			return l, nil
		}
		return Value{N: 0}, nil
	case "OR":
		if r.N != 0 {
			return Value{N: 1}, nil
		}
		return l, nil
	}
	return Value{}, ErrNotConst
}

func constCall(x *CallExpr) (Value, error) {
	switch x.Fn {
	case "RND":
		return Value{N: rand.Float64()}, nil
	case "PI":
		return Value{N: math.Pi}, nil
	case "INKEY$", "SCREEN$", "ATTR", "POINT":
		return Value{}, ErrNotConst
	}
	arg, err := ConstEval(x.Args[0])
	if err != nil {
		return Value{}, err
	}
	switch x.Fn {
	case "SIN":
		return Value{N: math.Sin(arg.N)}, nil
	case "COS":
		return Value{N: math.Cos(arg.N)}, nil
	case "TAN":
		return Value{N: math.Tan(arg.N)}, nil
	case "ASN":
		return Value{N: math.Asin(arg.N)}, nil
	case "ACS":
		return Value{N: math.Acos(arg.N)}, nil
	case "ATN":
		return Value{N: math.Atan(arg.N)}, nil
	case "LN":
		if arg.N <= 0 {
			return Value{}, &EvalError{Msg: "LN braucht eine Zahl groesser als 0"}
		}
		return Value{N: math.Log(arg.N)}, nil
	case "EXP":
		return Value{N: math.Exp(arg.N)}, nil
	case "INT":
		return Value{N: math.Floor(arg.N)}, nil
	case "SQR":
		if arg.N < 0 {
			return Value{}, &EvalError{Msg: "aus einer negativen Zahl kann man keine Wurzel ziehen"}
		}
		return Value{N: math.Sqrt(arg.N)}, nil
	case "SGN":
		if arg.N > 0 {
			return Value{N: 1}, nil
		}
		if arg.N < 0 {
			return Value{N: -1}, nil
		}
		return Value{N: 0}, nil
	case "ABS":
		return Value{N: math.Abs(arg.N)}, nil
	case "LEN":
		return Value{N: float64(len([]rune(arg.S)))}, nil
	case "CODE":
		rs := []rune(arg.S)
		if len(rs) == 0 {
			return Value{N: 0}, nil
		}
		c, _ := zx.CodeFromRune(rs[0])
		return Value{N: float64(c)}, nil
	case "VAL":
		f, err := strconv.ParseFloat(strings.TrimSpace(arg.S), 64)
		if err != nil {
			return Value{}, &EvalError{Msg: "VAL: das ist keine Zahl: " + arg.S}
		}
		return Value{N: f}, nil
	case "STR$":
		return Value{IsStr: true, S: zx.FormatNum(arg.N)}, nil
	case "CHR$":
		return Value{IsStr: true, S: string(zx.RuneFromCode(byte(int(arg.N))))}, nil
	}
	return Value{}, ErrNotConst
}
