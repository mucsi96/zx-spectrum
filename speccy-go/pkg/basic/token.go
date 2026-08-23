// Package basic contains the Sinclair-BASIC-subset front end: lexer,
// parser, AST and a constant evaluator (used for instant direct-mode
// commands in the shell).
package basic

import "strings"

type TokKind int

const (
	TokEOF TokKind = iota
	TokNumber
	TokString  // string literal, Text holds the decoded value
	TokIdent   // variable name, Text lowercase, Str reports trailing $
	TokKeyword // Text holds canonical uppercase spelling
	TokOp      // one of + - * / ^ = < > <= >= <> ( ) , ; : '
	TokRem     // the text after REM
	TokBad     // unrecognised input
)

type Token struct {
	Kind TokKind
	Text string
	Num  float64
	Str  bool // TokIdent: name ends in $
	Pos  int  // rune offset in the line
	End  int  // rune offset just past the token
}

// keywords the lexer recognises (canonical spelling, uppercase).
// GO TO and GO SUB are folded into GOTO/GOSUB by the lexer.
var keywords = map[string]string{
	"NEW": "NEW", "BORDER": "BORDER", "CONT": "CONT", "DIM": "DIM",
	"REM": "REM", "FOR": "FOR", "GOTO": "GOTO", "GOSUB": "GOSUB",
	"INPUT": "INPUT", "LOAD": "LOAD", "LIST": "LIST", "LLIST": "LIST",
	"LET": "LET", "PAUSE": "PAUSE", "NEXT": "NEXT", "POKE": "POKE",
	"PRINT": "PRINT", "LPRINT": "PRINT", "PLOT": "PLOT", "RUN": "RUN",
	"SAVE": "SAVE", "RANDOMIZE": "RANDOMIZE", "IF": "IF", "CLS": "CLS",
	"DRAW": "DRAW", "CLEAR": "CLEAR", "RETURN": "RETURN", "COPY": "COPY",
	"STOP": "STOP", "THEN": "THEN", "TO": "TO", "STEP": "STEP",
	"AND": "AND", "OR": "OR", "NOT": "NOT", "AT": "AT", "TAB": "TAB",
	"INK": "INK", "PAPER": "PAPER", "FLASH": "FLASH", "BRIGHT": "BRIGHT",
	"INVERSE": "INVERSE", "OVER": "OVER", "BEEP": "BEEP", "CIRCLE": "CIRCLE",
	"READ": "READ", "DATA": "DATA", "RESTORE": "RESTORE",
	"SGN": "SGN", "ABS": "ABS", "SQR": "SQR", "VAL": "VAL", "LEN": "LEN",
	"USR": "USR", "SIN": "SIN", "COS": "COS", "TAN": "TAN", "ASN": "ASN",
	"ACS": "ACS", "ATN": "ATN", "LN": "LN", "EXP": "EXP", "INT": "INT",
	"RND": "RND", "STR$": "STR$", "CHR$": "CHR$", "CODE": "CODE",
	"PEEK": "PEEK", "IN": "IN", "OUT": "OUT", "INKEY$": "INKEY$", "PI": "PI",
	"BIN": "BIN", "SCREEN$": "SCREEN$", "ATTR": "ATTR", "POINT": "POINT",
	"VAL$": "VAL$", "CAT": "CAT", "ERASE": "ERASE", "MERGE": "MERGE",
	"VERIFY": "VERIFY", "DEF": "DEF", "FN": "FN", "LINE": "LINE",
	"OPEN": "OPEN", "CLOSE": "CLOSE", "MOVE": "MOVE", "FORMAT": "FORMAT",
}

// IsKeywordWord reports whether an identifier spelling is reserved.
func IsKeywordWord(w string) bool {
	_, ok := keywords[strings.ToUpper(w)]
	return ok
}
