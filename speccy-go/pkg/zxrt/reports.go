// Package zxrt is the runtime that transpiled BASIC programs (and the
// shell's direct mode) run against: printing, drawing, input, sound and
// the Spectrum-style report messages — auf Deutsch.
package zxrt

import "fmt"

// Report is the Spectrum-style end-of-run message ("0 OK, 20:1").
// Runtime errors panic with a *Report; Main recovers it.
type Report struct {
	Code string // "0".."9", "A".."R" like the original
	Msg  string // German text
}

func (r *Report) Error() string { return r.Code + " " + r.Msg }

// reportTexts mirrors the original report table, in German.
var reportTexts = map[string]string{
	"0": "OK",
	"1": "NEXT ohne FOR",
	"2": "Variable nicht gefunden",
	"3": "Falscher Index",
	"4": "Speicher voll",
	"5": "Kein Platz mehr auf dem Bildschirm",
	"6": "Zahl zu gross",
	"7": "RETURN ohne GOSUB",
	"8": "Keine Eingabe mehr da",
	"9": "STOP-Anweisung",
	"A": "Unerlaubter Wert",
	"B": "Zahl ausserhalb des Bereichs",
	"C": "Unsinn im BASIC",
	"D": "BREAK - CONT geht nicht",
	"E": "Keine DATA mehr",
	"F": "Falscher Dateiname",
	"G": "Zeile zu lang",
	"H": "STOP bei INPUT",
	"I": "FOR ohne NEXT",
	"J": "Falsches Geraet",
	"K": "Falsche Farbe",
	"L": "BREAK im Programm",
	"M": "RAMTOP zu gross",
	"N": "Anweisung verloren",
	"O": "Falscher Datenstrom",
	"P": "FN ohne DEF",
	"Q": "Parameter falsch",
	"R": "Datei nicht gefunden",
}

// ReportText returns the German text for a report code.
func ReportText(code string) string { return reportTexts[code] }

// Rep panics with the report for the given code.
func Rep(code string) {
	panic(&Report{Code: code, Msg: reportTexts[code]})
}

// RepMsg panics with a report carrying a custom detail message.
func RepMsg(code, detail string) {
	panic(&Report{Code: code, Msg: reportTexts[code] + ": " + detail})
}

// FormatReport renders "0 OK, 20:1" like the Spectrum did.
func FormatReport(r *Report, line, stmt int) string {
	return fmt.Sprintf("%s %s, %d:%d", r.Code, r.Msg, line, stmt)
}
