package zx

import (
	"math"
	"strconv"
	"strings"
)

// FormatNum renders a number the way the Spectrum prints it: integers
// without a decimal point, everything else with up to 8 significant
// digits, large/small values in E notation.
func FormatNum(f float64) string {
	if math.IsInf(f, 1) {
		return "unendlich"
	}
	if math.IsInf(f, -1) {
		return "-unendlich"
	}
	if math.IsNaN(f) {
		return "?"
	}
	if f == math.Trunc(f) && math.Abs(f) < 1e9 {
		return strconv.FormatFloat(f, 'f', -1, 64)
	}
	s := strconv.FormatFloat(f, 'g', 8, 64)
	s = strings.ReplaceAll(s, "e", "E")
	return s
}
