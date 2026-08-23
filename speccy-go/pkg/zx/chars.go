// Package zx implements the ZX-Spectrum-like display model: a 256x192
// bitmap with 32x24 colour attributes, the character set, keyboard matrix
// and the framebuffer / headless display backends.
package zx

// Character codes follow the ZX Spectrum layout where practical:
//
//	32..126  ASCII (code 94 '^' renders as the Spectrum up-arrow,
//	         code 96 '`' renders as the pound sign)
//	127      (c) copyright sign
//	128..143 2x2 block ("mosaic") graphics
//	144..164 user-defined graphics A..U (default glyphs: the letters)
//
// Program text is stored as Go strings (runes); these helpers convert
// between runes and screen codes.

const (
	CodeCopyright  = 127
	CodeBlockFirst = 128
	CodeBlockLast  = 143
	CodeUDGFirst   = 144
	CodeUDGLast    = 164
)

// UDGRuneBase is the private-use rune that represents UDG "A".
const UDGRuneBase rune = 0xE000

// blockRunes maps block codes 128..143 to Unicode quadrant characters.
// Bit 0 = top right, bit 1 = top left, bit 2 = bottom right, bit 3 = bottom left.
var blockRunes = [16]rune{
	' ', // 0000
	'▝', // ▝ top right
	'▘', // ▘ top left
	'▀', // ▀ top half
	'▗', // ▗ bottom right
	'▐', // ▐ right half
	'▞', // ▞ top right + bottom left
	'▜', // ▜ all but bottom left
	'▖', // ▖ bottom left
	'▚', // ▚ top left + bottom right
	'▌', // ▌ left half
	'▛', // ▛ all but bottom right
	'▄', // ▄ bottom half
	'▟', // ▟ all but top left
	'▙', // ▙ all but top right
	'█', // █ full block
}

// CodeFromRune converts a rune from program text to a screen code.
func CodeFromRune(r rune) (byte, bool) {
	switch {
	case r >= 32 && r <= 126:
		return byte(r), true
	case r == '£':
		return 96, true
	case r == '©':
		return CodeCopyright, true
	case r == '↑':
		return 94, true
	case r >= UDGRuneBase && r < UDGRuneBase+21:
		return byte(CodeUDGFirst + int(r-UDGRuneBase)), true
	}
	for i, b := range blockRunes {
		if i > 0 && r == b {
			return byte(CodeBlockFirst + i), true
		}
	}
	return 0, false
}

// RuneFromCode converts a screen code back to the rune used in program text.
func RuneFromCode(c byte) rune {
	switch {
	case c == 96:
		return '£'
	case c == CodeCopyright:
		return '©'
	case c >= 32 && c <= 126:
		return rune(c)
	case c >= CodeBlockFirst && c <= CodeBlockLast:
		return blockRunes[c-CodeBlockFirst]
	case c >= CodeUDGFirst && c <= CodeUDGLast:
		return UDGRuneBase + rune(c-CodeUDGFirst)
	}
	return ' '
}

// BlockRune returns the rune for a block graphic with the given bit pattern (0..15).
func BlockRune(bits int) rune { return blockRunes[bits&15] }
