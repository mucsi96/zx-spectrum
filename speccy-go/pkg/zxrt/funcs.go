package zxrt

import (
	"math"
	"strconv"
	"strings"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// Pure helper functions used by generated code. They panic with a
// *Report on Spectrum-style errors.

func B2F(b bool) float64 {
	if b {
		return 1
	}
	return 0
}

func Div(a, b float64) float64 {
	if b == 0 {
		Rep("6") // like the original: division by zero is "number too big"
	}
	return a / b
}

func Pow(a, b float64) float64 {
	v := math.Pow(a, b)
	if math.IsInf(v, 0) || math.IsNaN(v) {
		Rep("6")
	}
	return v
}

func Sqr(a float64) float64 {
	if a < 0 {
		Rep("A")
	}
	return math.Sqrt(a)
}

func Ln(a float64) float64 {
	if a <= 0 {
		Rep("A")
	}
	return math.Log(a)
}

func Exp(a float64) float64 {
	v := math.Exp(a)
	if math.IsInf(v, 0) {
		Rep("6")
	}
	return v
}

func Asn(a float64) float64 {
	if a < -1 || a > 1 {
		Rep("A")
	}
	return math.Asin(a)
}

func Acs(a float64) float64 {
	if a < -1 || a > 1 {
		Rep("A")
	}
	return math.Acos(a)
}

func Sin(a float64) float64  { return math.Sin(a) }
func Cos(a float64) float64  { return math.Cos(a) }
func Tan(a float64) float64  { return math.Tan(a) }
func Atn(a float64) float64  { return math.Atan(a) }
func IntF(a float64) float64 { return math.Floor(a) }
func Abs(a float64) float64  { return math.Abs(a) }

func Sgn(a float64) float64 {
	if a > 0 {
		return 1
	}
	if a < 0 {
		return -1
	}
	return 0
}

func AndN(a, b float64) float64 {
	if b != 0 {
		return a
	}
	return 0
}

func OrN(a, b float64) float64 {
	if b != 0 {
		return 1
	}
	return a
}

func NotN(a float64) float64 { return B2F(a == 0) }

func AndS(s string, b float64) string {
	if b != 0 {
		return s
	}
	return ""
}

func Neg(a float64) float64 { return -a }

func Val(s string) float64 {
	f, err := strconv.ParseFloat(strings.TrimSpace(s), 64)
	if err != nil {
		RepMsg("C", "VAL versteht "+strconv.Quote(s)+" nicht")
	}
	return f
}

func StrS(f float64) string { return zx.FormatNum(f) }

func Chr(f float64) string {
	n := int(math.Round(f))
	if n < 0 || n > 255 {
		Rep("B")
	}
	if n == 13 {
		return "\r"
	}
	if n < 32 || n > 164 {
		return " "
	}
	return string(zx.RuneFromCode(byte(n)))
}

func CodeF(s string) float64 {
	rs := []rune(s)
	if len(rs) == 0 {
		return 0
	}
	c, ok := zx.CodeFromRune(rs[0])
	if !ok {
		return 0
	}
	return float64(c)
}

func LenF(s string) float64 { return float64(len([]rune(s))) }

// round converts a BASIC number that must be an integer.
func round(f float64) int { return int(math.Round(f)) }

// Slice implements s$(from TO to), 1-based inclusive like the Spectrum.
// hasFrom/hasTo distinguish open ends.
func Slice(s string, from, to float64, hasFrom, hasTo bool) string {
	rs := []rune(s)
	a, b := 1, len(rs)
	if hasFrom {
		a = round(from)
	}
	if hasTo {
		b = round(to)
	}
	if a > b {
		return "" // like the original: an empty slice is fine
	}
	if a < 1 || b > len(rs) {
		Rep("3")
	}
	return string(rs[a-1 : b])
}

// Idx1 is s$(n): the single character at 1-based position n.
func Idx1(s string, n float64) string {
	rs := []rune(s)
	i := round(n)
	if i < 1 || i > len(rs) {
		Rep("3")
	}
	return string(rs[i-1])
}

// SliceAssign implements LET a$(from TO to) = v$: the target range is
// replaced, padded with spaces or truncated to the range length.
func SliceAssign(dst string, from, to float64, hasFrom, hasTo bool, val string) string {
	rs := []rune(dst)
	a, b := 1, len(rs)
	if hasFrom {
		a = round(from)
	}
	if hasTo {
		b = round(to)
	}
	if a > b {
		return dst
	}
	if a < 1 || b > len(rs) {
		Rep("3")
	}
	vs := []rune(val)
	for i := a - 1; i < b; i++ {
		if i-(a-1) < len(vs) {
			rs[i] = vs[i-(a-1)]
		} else {
			rs[i] = ' '
		}
	}
	return string(rs)
}

// ---------- arrays ----------

// NumArr is a DIMed numeric array, 1-based like the Spectrum.
type NumArr struct {
	Dims []int
	Data []float64
}

// StrArr is a DIMed string array.
type StrArr struct {
	Dims []int
	Data []string
}

func dimsSize(dims []float64) ([]int, int) {
	di := make([]int, len(dims))
	size := 1
	for i, d := range dims {
		n := round(d)
		if n < 1 || n > 100000 {
			Rep("B")
		}
		di[i] = n
		size *= n
		if size > 5000000 {
			Rep("4")
		}
	}
	return di, size
}

func NewNumArr(dims ...float64) *NumArr {
	di, size := dimsSize(dims)
	return &NumArr{Dims: di, Data: make([]float64, size)}
}

func NewStrArr(dims ...float64) *StrArr {
	di, size := dimsSize(dims)
	a := &StrArr{Dims: di, Data: make([]string, size)}
	return a
}

func arrOffset(dims []int, idx []float64) int {
	if len(idx) != len(dims) {
		Rep("3")
	}
	off := 0
	for i, x := range idx {
		n := round(x)
		if n < 1 || n > dims[i] {
			Rep("3")
		}
		off = off*dims[i] + (n - 1)
	}
	return off
}

func (a *NumArr) Get(idx ...float64) float64 {
	if a == nil {
		Rep("2")
	}
	return a.Data[arrOffset(a.Dims, idx)]
}

func (a *NumArr) Set(v float64, idx ...float64) {
	if a == nil {
		Rep("2")
	}
	a.Data[arrOffset(a.Dims, idx)] = v
}

func (a *StrArr) Get(idx ...float64) string {
	if a == nil {
		Rep("2")
	}
	return a.Data[arrOffset(a.Dims, idx)]
}

func (a *StrArr) Set(v string, idx ...float64) {
	if a == nil {
		Rep("2")
	}
	a.Data[arrOffset(a.Dims, idx)] = v
}

// ---------- DATA ----------

// DV is one DATA value with the line it came from (for RESTORE).
type DV struct {
	Line  int
	IsStr bool
	S     string
	N     float64
}

func ReadNum(idx *int, data []DV) float64 {
	if *idx >= len(data) {
		Rep("E")
	}
	v := data[*idx]
	*idx++
	if v.IsStr {
		RepMsg("C", "READ erwartet eine Zahl, DATA hat aber Text")
	}
	return v.N
}

func ReadStr(idx *int, data []DV) string {
	if *idx >= len(data) {
		Rep("E")
	}
	v := data[*idx]
	*idx++
	if v.IsStr {
		return v.S
	}
	return zx.FormatNum(v.N)
}

// RestoreIdx returns the index of the first DATA value at or after the
// given line.
func RestoreIdx(data []DV, line float64) int {
	target := round(line)
	for i, v := range data {
		if v.Line >= target {
			return i
		}
	}
	return len(data)
}

// ResolveLine returns the first program line >= target (GO TO 25 lands on
// line 30 if 25 does not exist), or -1 when the program just ends there.
func ResolveLine(lines []int, target float64) int {
	t := round(target)
	if t < 0 || t > 9999 {
		Rep("B")
	}
	for _, l := range lines {
		if l >= t {
			return l
		}
	}
	return -1
}
