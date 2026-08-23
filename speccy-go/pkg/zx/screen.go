package zx

import "sync"

// Screen geometry.
const (
	Cols     = 32               // character columns
	Rows     = 24               // character rows (22,23 form the "lower screen")
	PixW     = 256              // bitmap width
	PixH     = 192              // bitmap height
	PlotH    = 176              // PLOT y range is 0..175 (bottom two rows are reserved)
	BorderX  = 32               // border pixels left/right in the rendered frame
	BorderY  = 24               // border pixels top/bottom in the rendered frame
	FrameW   = PixW + 2*BorderX // 320
	FrameH   = PixH + 2*BorderY // 240
	RowUpper = 22               // first row of the lower screen
)

// Attribute byte, ZX layout: bits 0-2 ink, 3-5 paper, bit 6 bright, bit 7 flash.
const (
	AttrBright byte = 0x40
	AttrFlash  byte = 0x80
)

// MakeAttr packs ink/paper/bright/flash into a ZX attribute byte.
func MakeAttr(ink, paper byte, bright, flash bool) byte {
	a := ink&7 | (paper&7)<<3
	if bright {
		a |= AttrBright
	}
	if flash {
		a |= AttrFlash
	}
	return a
}

// Paint describes how an operation colours the cells it touches.
// For Ink and Paper: 0..7 set the colour, 8 leaves it unchanged
// ("transparent"), 9 picks a contrasting colour. For Bright and
// Flash: 0 clears, 1 sets, 8 leaves unchanged.
type Paint struct {
	Ink, Paper, Bright, Flash byte
}

// DefaultPaint returns black ink on white paper.
func DefaultPaint() Paint { return Paint{Ink: 0, Paper: 7, Bright: 0, Flash: 0} }

func applyPaint(old byte, p Paint) byte {
	ink := old & 7
	paper := (old >> 3) & 7
	bright := old&AttrBright != 0
	flash := old&AttrFlash != 0
	switch {
	case p.Paper <= 7:
		paper = p.Paper
	case p.Paper == 9:
		if ink >= 4 {
			paper = 0
		} else {
			paper = 7
		}
	}
	switch {
	case p.Ink <= 7:
		ink = p.Ink
	case p.Ink == 9:
		if paper >= 4 {
			ink = 0
		} else {
			ink = 7
		}
	}
	if p.Bright != 8 {
		bright = p.Bright != 0
	}
	if p.Flash != 8 {
		flash = p.Flash != 0
	}
	return MakeAttr(ink, paper, bright, flash)
}

// ApplyPaint applies a Paint to an attribute byte (public wrapper for
// runtime code that needs to precompute attributes, e.g. for CLS).
func ApplyPaint(old byte, p Paint) byte { return applyPaint(old, p) }

// Palette: index 0..7 normal, 8..15 bright.
var Palette = [16][3]byte{
	{0x00, 0x00, 0x00}, {0x00, 0x00, 0xD7}, {0xD7, 0x00, 0x00}, {0xD7, 0x00, 0xD7},
	{0x00, 0xD7, 0x00}, {0x00, 0xD7, 0xD7}, {0xD7, 0xD7, 0x00}, {0xD7, 0xD7, 0xD7},
	{0x00, 0x00, 0x00}, {0x00, 0x00, 0xFF}, {0xFF, 0x00, 0x00}, {0xFF, 0x00, 0xFF},
	{0x00, 0xFF, 0x00}, {0x00, 0xFF, 0xFF}, {0xFF, 0xFF, 0x00}, {0xFF, 0xFF, 0xFF},
}

// Screen is the ZX display model: a 256x192 bitmap, 32x24 attribute
// cells, a parallel character grid (for SCREEN$ and tests) and a border
// colour. All methods are safe for concurrent use.
type Screen struct {
	mu     sync.Mutex
	bitmap [PixH][Cols]byte // 8 pixels per byte, bit 7 leftmost
	attrs  [Rows][Cols]byte
	chars  [Rows][Cols]byte // 0 = unknown/graphics
	border byte
	dirty  bool
}

func NewScreen() *Screen {
	s := &Screen{}
	s.ClearAll(MakeAttr(0, 7, false, false))
	return s
}

func (s *Screen) markDirty() { s.dirty = true }

// TakeDirty reports whether the screen changed since the last call and resets the flag.
func (s *Screen) TakeDirty() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	d := s.dirty
	s.dirty = false
	return d
}

func (s *Screen) SetBorder(c byte) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.border = c & 7
	s.markDirty()
}

func (s *Screen) Border() byte {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.border
}

// ClearAll clears the whole screen (bitmap and attributes) to the given attribute.
func (s *Screen) ClearAll(attr byte) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.clearLines(0, Rows-1, attr)
}

// ClearLines clears character rows from..to (inclusive).
func (s *Screen) ClearLines(from, to int, attr byte) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.clearLines(from, to, attr)
}

func (s *Screen) clearLines(from, to int, attr byte) {
	if from < 0 {
		from = 0
	}
	if to >= Rows {
		to = Rows - 1
	}
	for r := from; r <= to; r++ {
		for c := 0; c < Cols; c++ {
			s.attrs[r][c] = attr
			s.chars[r][c] = ' '
		}
		for y := r * 8; y < r*8+8; y++ {
			for c := 0; c < Cols; c++ {
				s.bitmap[y][c] = 0
			}
		}
	}
	s.markDirty()
}

// PutChar draws a character glyph at the given cell.
func (s *Screen) PutChar(row, col int, code byte, p Paint, over, inverse bool) {
	if row < 0 || row >= Rows || col < 0 || col >= Cols {
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	g := Glyph(code)
	for i := 0; i < 8; i++ {
		b := g[i]
		if inverse {
			b = ^b
		}
		if over {
			s.bitmap[row*8+i][col] ^= b
		} else {
			s.bitmap[row*8+i][col] = b
		}
	}
	s.attrs[row][col] = applyPaint(s.attrs[row][col], p)
	if over {
		s.chars[row][col] = 0
	} else {
		s.chars[row][col] = code
	}
	s.markDirty()
}

// SetAttr paints a cell's attribute without touching the bitmap.
func (s *Screen) SetAttr(row, col int, p Paint) {
	if row < 0 || row >= Rows || col < 0 || col >= Cols {
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.attrs[row][col] = applyPaint(s.attrs[row][col], p)
	s.markDirty()
}

// AttrAt returns the raw attribute byte of a cell.
func (s *Screen) AttrAt(row, col int) byte {
	s.mu.Lock()
	defer s.mu.Unlock()
	if row < 0 || row >= Rows || col < 0 || col >= Cols {
		return 0
	}
	return s.attrs[row][col]
}

// CharAt returns the character last printed at a cell (0 if graphics/unknown).
func (s *Screen) CharAt(row, col int) byte {
	s.mu.Lock()
	defer s.mu.Unlock()
	if row < 0 || row >= Rows || col < 0 || col >= Cols {
		return 0
	}
	return s.chars[row][col]
}

// ScrollUp scrolls character rows 0..21 (the upper screen) up by one row.
func (s *Screen) ScrollUp(attr byte) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for y := 0; y < (RowUpper-1)*8; y++ {
		s.bitmap[y] = s.bitmap[y+8]
	}
	for y := (RowUpper - 1) * 8; y < RowUpper*8; y++ {
		s.bitmap[y] = [Cols]byte{}
	}
	for r := 0; r < RowUpper-1; r++ {
		s.attrs[r] = s.attrs[r+1]
		s.chars[r] = s.chars[r+1]
	}
	for c := 0; c < Cols; c++ {
		s.attrs[RowUpper-1][c] = attr
		s.chars[RowUpper-1][c] = ' '
	}
	s.markDirty()
}

// plotPixel operates on absolute bitmap coordinates (y grows downward).
func (s *Screen) plotPixel(x, y int, p Paint, over, inverse bool) {
	if x < 0 || x >= PixW || y < 0 || y >= PixH {
		return
	}
	mask := byte(0x80) >> (x & 7)
	b := &s.bitmap[y][x>>3]
	switch {
	case over:
		*b ^= mask
	case inverse:
		*b &^= mask
	default:
		*b |= mask
	}
	row, col := y/8, x/8
	s.attrs[row][col] = applyPaint(s.attrs[row][col], p)
	s.chars[row][col] = 0
	s.markDirty()
}

// Plot sets one pixel, absolute coordinates.
func (s *Screen) Plot(x, y int, p Paint, over, inverse bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.plotPixel(x, y, p, over, inverse)
}

// Pixel reports whether the pixel at absolute coordinates is set.
func (s *Screen) Pixel(x, y int) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if x < 0 || x >= PixW || y < 0 || y >= PixH {
		return false
	}
	return s.bitmap[y][x>>3]&(byte(0x80)>>(x&7)) != 0
}

// Line draws a line between absolute coordinates (Bresenham).
func (s *Screen) Line(x0, y0, x1, y1 int, p Paint, over, inverse bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	dx, dy := x1-x0, y1-y0
	sx, sy := 1, 1
	if dx < 0 {
		dx, sx = -dx, -1
	}
	if dy < 0 {
		dy, sy = -dy, -1
	}
	err := dx - dy
	x, y := x0, y0
	for {
		s.plotPixel(x, y, p, over, inverse)
		if x == x1 && y == y1 {
			break
		}
		e2 := 2 * err
		if e2 > -dy {
			err -= dy
			x += sx
		}
		if e2 < dx {
			err += dx
			y += sy
		}
	}
}

// Circle draws a circle outline (midpoint algorithm), absolute centre coordinates.
func (s *Screen) Circle(cx, cy, r int, p Paint, over, inverse bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if r < 0 {
		return
	}
	x, y := r, 0
	e := 1 - r
	put8 := func(dx, dy int) {
		s.plotPixel(cx+dx, cy+dy, p, over, inverse)
		s.plotPixel(cx-dx, cy+dy, p, over, inverse)
		s.plotPixel(cx+dx, cy-dy, p, over, inverse)
		s.plotPixel(cx-dx, cy-dy, p, over, inverse)
		s.plotPixel(cx+dy, cy+dx, p, over, inverse)
		s.plotPixel(cx-dy, cy+dx, p, over, inverse)
		s.plotPixel(cx+dy, cy-dx, p, over, inverse)
		s.plotPixel(cx-dy, cy-dx, p, over, inverse)
	}
	for x >= y {
		put8(x, y)
		y++
		if e < 0 {
			e += 2*y + 1
		} else {
			x--
			e += 2*(y-x) + 1
		}
	}
}

// Render draws the full 320x240 frame (border included) as RGBA into dst,
// which must be at least FrameW*FrameH*4 bytes. flash selects the flash phase.
func (s *Screen) Render(dst []byte, flash bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	bc := Palette[s.border&7]
	// Border: top and bottom bands plus side bands are filled row by row below.
	for y := 0; y < FrameH; y++ {
		inY := y >= BorderY && y < BorderY+PixH
		rowOff := y * FrameW * 4
		if !inY {
			for x := 0; x < FrameW; x++ {
				o := rowOff + x*4
				dst[o], dst[o+1], dst[o+2], dst[o+3] = bc[0], bc[1], bc[2], 0xFF
			}
			continue
		}
		for x := 0; x < BorderX; x++ {
			o := rowOff + x*4
			dst[o], dst[o+1], dst[o+2], dst[o+3] = bc[0], bc[1], bc[2], 0xFF
			o = rowOff + (FrameW-1-x)*4
			dst[o], dst[o+1], dst[o+2], dst[o+3] = bc[0], bc[1], bc[2], 0xFF
		}
		py := y - BorderY
		row := py / 8
		for col := 0; col < Cols; col++ {
			attr := s.attrs[row][col]
			ink := attr & 7
			paper := (attr >> 3) & 7
			if attr&AttrBright != 0 {
				ink += 8
				paper += 8
			}
			if attr&AttrFlash != 0 && flash {
				ink, paper = paper, ink
			}
			ic, pc := Palette[ink], Palette[paper]
			bits := s.bitmap[py][col]
			base := rowOff + (BorderX+col*8)*4
			for b := 0; b < 8; b++ {
				c := pc
				if bits&(0x80>>b) != 0 {
					c = ic
				}
				o := base + b*4
				dst[o], dst[o+1], dst[o+2], dst[o+3] = c[0], c[1], c[2], 0xFF
			}
		}
	}
}

// Snapshot / restore for handing the screen between the shell and a
// compiled program.

type ScreenDump struct {
	Bitmap [PixH][Cols]byte
	Attrs  [Rows][Cols]byte
	Chars  [Rows][Cols]byte
	Border byte
}

func (s *Screen) Dump() *ScreenDump {
	s.mu.Lock()
	defer s.mu.Unlock()
	d := &ScreenDump{Border: s.border}
	d.Bitmap = s.bitmap
	d.Attrs = s.attrs
	d.Chars = s.chars
	return d
}

func (s *Screen) Restore(d *ScreenDump) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.bitmap = d.Bitmap
	s.attrs = d.Attrs
	s.chars = d.Chars
	s.border = d.Border
	s.markDirty()
}

// TextLine returns the visible characters of one row as a string (helper
// for tests and SCREEN$-style reads); unknown cells read as spaces.
func (s *Screen) TextLine(row int) string {
	s.mu.Lock()
	defer s.mu.Unlock()
	out := make([]rune, Cols)
	for c := 0; c < Cols; c++ {
		code := s.chars[row][c]
		if code == 0 {
			out[c] = ' '
		} else {
			out[c] = RuneFromCode(code)
		}
	}
	return string(out)
}
