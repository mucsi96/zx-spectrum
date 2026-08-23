package zxrt

import (
	"math"
	"math/rand"
	"os"
	"sync"
	"time"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// RT is the runtime a BASIC program (or the shell's direct mode) talks to.
type RT struct {
	S      *zx.Screen
	Disp   zx.Display
	In     zx.Source // nil in headless test runs
	Beeper *zx.Beeper
	Vars   *VarStore

	// print position, upper screen
	atRow, atCol int

	// permanent colours (INK statement etc.); ink/paper 0..9
	permInk, permPaper    byte
	permBright, permFlash byte // 0 or 1
	permOver, permInverse bool

	// temporary colours from PRINT items / PLOT prefixes; -1 = unset
	tmpInk, tmpPaper, tmpBright, tmpFlash int
	tmpOver, tmpInverse                   int

	// graphics cursor, BASIC coordinates
	lastX, lastY float64

	curLine, curStmt int

	rng *rand.Rand

	scriptInput []string // INPUT lines for headless test runs
	lower       lowerState
	turbo       bool // SPECCY_TURBO=1: skip PAUSE/BEEP waits (tests)

	frameStop chan struct{}
	frameWG   sync.WaitGroup
}

// New creates a runtime around existing screen/display/input (the shell
// uses this to share its screen).
func New(s *zx.Screen, disp zx.Display, in zx.Source, beeper *zx.Beeper, vars *VarStore) *RT {
	rt := &RT{
		S: s, Disp: disp, In: in, Beeper: beeper, Vars: vars,
		permInk: 0, permPaper: 7,
		rng:   rand.New(rand.NewSource(time.Now().UnixNano())),
		turbo: os.Getenv("SPECCY_TURBO") == "1",
	}
	rt.resetTemps()
	return rt
}

func (rt *RT) resetTemps() {
	rt.tmpInk, rt.tmpPaper, rt.tmpBright, rt.tmpFlash = -1, -1, -1, -1
	rt.tmpOver, rt.tmpInverse = -1, -1
}

// Stmt is called by generated code before every statement: it updates
// the report position, resets temporary colours and polls BREAK.
func (rt *RT) Stmt(line, stmt int) {
	rt.curLine, rt.curStmt = line, stmt
	rt.resetTemps()
	rt.checkBreak()
}

// Where returns the current line/statement for reports.
func (rt *RT) Where() (int, int) { return rt.curLine, rt.curStmt }

func (rt *RT) checkBreak() {
	if rt.In == nil {
		return
	}
	m := rt.In.Matrix()
	if m.Down(zx.KCS) && m.Down(zx.KSpace) {
		Rep("L")
	}
}

// paint returns the effective Paint (permanent overridden by temporary).
func (rt *RT) paint() zx.Paint {
	p := zx.Paint{Ink: rt.permInk, Paper: rt.permPaper, Bright: rt.permBright, Flash: rt.permFlash}
	if rt.tmpInk >= 0 {
		p.Ink = byte(rt.tmpInk)
	}
	if rt.tmpPaper >= 0 {
		p.Paper = byte(rt.tmpPaper)
	}
	if rt.tmpBright >= 0 {
		p.Bright = byte(rt.tmpBright)
	}
	if rt.tmpFlash >= 0 {
		p.Flash = byte(rt.tmpFlash)
	}
	return p
}

func (rt *RT) effOver() bool {
	if rt.tmpOver >= 0 {
		return rt.tmpOver != 0
	}
	return rt.permOver
}

func (rt *RT) effInverse() bool {
	if rt.tmpInverse >= 0 {
		return rt.tmpInverse != 0
	}
	return rt.permInverse
}

// clsAttr is the attribute cells get when cleared.
func (rt *RT) clsAttr() byte {
	return zx.ApplyPaint(zx.MakeAttr(0, 7, false, false), rt.paint())
}

// ---------- statements ----------

func (rt *RT) Cls() {
	rt.S.ClearAll(rt.clsAttr())
	rt.atRow, rt.atCol = 0, 0
	rt.lastX, rt.lastY = 0, 0
}

func (rt *RT) Border(v float64) {
	n := round(v)
	if n < 0 || n > 7 {
		Rep("K")
	}
	rt.S.SetBorder(byte(n))
}

// SetColor handles INK/PAPER/... both as statements (perm=true) and as
// PRINT items or PLOT prefixes (perm=false).
func (rt *RT) SetColor(kind string, v float64, perm bool) {
	n := round(v)
	max := 9
	if kind == "BRIGHT" || kind == "FLASH" || kind == "INVERSE" || kind == "OVER" {
		max = 1
	}
	if n < 0 || n > max {
		if kind == "BRIGHT" || kind == "FLASH" {
			if n == 8 { // BRIGHT 8 = transparent, allowed
				max = 8
			}
		}
		if n < 0 || n > max {
			Rep("K")
		}
	}
	if perm {
		switch kind {
		case "INK":
			rt.permInk = byte(n)
		case "PAPER":
			rt.permPaper = byte(n)
		case "BRIGHT":
			rt.permBright = byte(n)
		case "FLASH":
			rt.permFlash = byte(n)
		case "INVERSE":
			rt.permInverse = n != 0
		case "OVER":
			rt.permOver = n != 0
		}
		return
	}
	switch kind {
	case "INK":
		rt.tmpInk = n
	case "PAPER":
		rt.tmpPaper = n
	case "BRIGHT":
		rt.tmpBright = n
	case "FLASH":
		rt.tmpFlash = n
	case "INVERSE":
		rt.tmpInverse = n
	case "OVER":
		rt.tmpOver = n
	}
}

func (rt *RT) Pause(v float64) {
	n := round(v)
	if n < 0 {
		Rep("B")
	}
	if rt.turbo {
		return
	}
	if rt.In == nil {
		if n > 0 {
			time.Sleep(time.Duration(n) * time.Second / 50)
		}
		return
	}
	// Drain pending events, then wait for a fresh key press.
	events := rt.In.Events()
	for {
		select {
		case <-events:
			continue
		default:
		}
		break
	}
	var deadline time.Time
	if n > 0 {
		deadline = time.Now().Add(time.Duration(n) * time.Second / 50)
	}
	for {
		var timeout <-chan time.Time
		if n > 0 {
			d := time.Until(deadline)
			if d <= 0 {
				return
			}
			timeout = time.After(d)
		}
		select {
		case ev, ok := <-events:
			if !ok {
				return
			}
			if ev.Down && ev.Key != zx.KNone {
				if ev.Key == zx.KSpace && ev.CS {
					Rep("L")
				}
				return
			}
		case <-timeout:
			return
		}
	}
}

func (rt *RT) Beep(dur, pitch float64) {
	if dur < 0 || dur > 10 {
		Rep("B")
	}
	if rt.turbo {
		return
	}
	if rt.Beeper != nil {
		rt.Beeper.Beep(dur, pitch)
	} else {
		time.Sleep(time.Duration(dur * float64(time.Second)))
	}
	rt.checkBreak()
}

func (rt *RT) Randomize(has bool, v float64) {
	if has && v != 0 {
		rt.rng = rand.New(rand.NewSource(int64(round(v))))
		return
	}
	rt.rng = rand.New(rand.NewSource(time.Now().UnixNano()))
}

func (rt *RT) Rnd() float64 { return rt.rng.Float64() }

// ---------- graphics ----------

func (rt *RT) checkXY(x, y float64) (int, int) {
	xi, yi := round(x), round(y)
	if xi < 0 || xi >= zx.PixW || yi < 0 || yi >= zx.PlotH {
		Rep("B")
	}
	return xi, yi
}

func (rt *RT) Plot(x, y float64) {
	xi, yi := rt.checkXY(x, y)
	rt.S.Plot(xi, zx.PlotH-1-yi, rt.paint(), rt.effOver(), rt.effInverse())
	rt.lastX, rt.lastY = float64(xi), float64(yi)
}

func (rt *RT) Draw(dx, dy float64) {
	x1, y1 := rt.lastX+dx, rt.lastY+dy
	xi, yi := rt.checkXY(x1, y1)
	rt.S.Line(round(rt.lastX), zx.PlotH-1-round(rt.lastY), xi, zx.PlotH-1-yi,
		rt.paint(), rt.effOver(), rt.effInverse())
	rt.lastX, rt.lastY = float64(xi), float64(yi)
}

// DrawArc implements DRAW x,y,a: a curve to the relative endpoint that
// turns through angle a (radians). Pixels outside the screen are clipped.
func (rt *RT) DrawArc(dx, dy, a float64) {
	if a == 0 || (dx == 0 && dy == 0) {
		rt.Draw(dx, dy)
		return
	}
	x0, y0 := rt.lastX, rt.lastY
	x1, y1 := x0+dx, y0+dy
	xi, yi := rt.checkXY(x1, y1)
	l := math.Hypot(dx, dy)
	// Centre of the arc's circle: on the perpendicular of the chord.
	mx, my := (x0+x1)/2, (y0+y1)/2
	h := l / (2 * math.Tan(a/2))
	nx, ny := -dy/l, dx/l
	cx, cy := mx+nx*h, my+ny*h
	r := math.Hypot(x0-cx, y0-cy)
	start := math.Atan2(y0-cy, x0-cx)
	steps := int(math.Abs(a)*16) + 8
	px, py := x0, y0
	paint := rt.paint()
	for i := 1; i <= steps; i++ {
		t := start + a*float64(i)/float64(steps)
		qx, qy := cx+r*math.Cos(t), cy+r*math.Sin(t)
		rt.S.Line(round(px), zx.PlotH-1-round(py), round(qx), zx.PlotH-1-round(qy),
			paint, rt.effOver(), rt.effInverse())
		px, py = qx, qy
	}
	rt.lastX, rt.lastY = float64(xi), float64(yi)
}

func (rt *RT) Circle(x, y, r float64) {
	xi, yi := rt.checkXY(x, y)
	rr := round(r)
	if rr < 0 {
		Rep("B")
	}
	rt.S.Circle(xi, zx.PlotH-1-yi, rr, rt.paint(), rt.effOver(), rt.effInverse())
	rt.lastX, rt.lastY = float64(xi), float64(yi)
}

// ---------- screen reads ----------

func (rt *RT) ScreenS(l, c float64) string {
	li, ci := round(l), round(c)
	if li < 0 || li >= zx.RowUpper || ci < 0 || ci >= zx.Cols {
		Rep("B")
	}
	code := rt.S.CharAt(li, ci)
	if code == 0 || code == ' ' {
		return ""
	}
	return string(zx.RuneFromCode(code))
}

func (rt *RT) AttrF(l, c float64) float64 {
	li, ci := round(l), round(c)
	if li < 0 || li >= zx.Rows || ci < 0 || ci >= zx.Cols {
		Rep("B")
	}
	return float64(rt.S.AttrAt(li, ci))
}

func (rt *RT) PointF(x, y float64) float64 {
	xi, yi := rt.checkXY(x, y)
	return B2F(rt.S.Pixel(xi, zx.PlotH-1-yi))
}

func (rt *RT) Inkey() string {
	if rt.In == nil {
		return ""
	}
	return zx.Inkey(rt.In.Matrix())
}

// ---------- variables ----------

func (rt *RT) LoadNum(name string) float64 { return rt.Vars.Nums[name] }
func (rt *RT) LoadStr(name string) string  { return rt.Vars.Strs[name] }
func (rt *RT) LoadNumArr(name string) *NumArr {
	return rt.Vars.NumArrs[name]
}
func (rt *RT) LoadStrArr(name string) *StrArr {
	return rt.Vars.StrArrs[name]
}
func (rt *RT) SaveNum(name string, v float64) { rt.Vars.Nums[name] = v }
func (rt *RT) SaveStr(name string, v string)  { rt.Vars.Strs[name] = v }
func (rt *RT) SaveNumArr(name string, a *NumArr) {
	if a != nil {
		rt.Vars.NumArrs[name] = a
	}
}
func (rt *RT) SaveStrArr(name string, a *StrArr) {
	if a != nil {
		rt.Vars.StrArrs[name] = a
	}
}

// ClearVars implements RUN/CLEAR: all variables gone.
func (rt *RT) ClearVars() {
	*rt.Vars = *NewVarStore()
}

// ClearCmd is the CLEAR statement: clear variables and the screen.
func (rt *RT) ClearCmd() {
	rt.ClearVars()
	rt.Cls()
}

// ---------- frame loop ----------

// StartFrames runs the 50Hz render loop (flash phase included) until
// StopFrames is called. The shell runs its own loop instead.
func (rt *RT) StartFrames() {
	rt.frameStop = make(chan struct{})
	rt.frameWG.Add(1)
	go func() {
		defer rt.frameWG.Done()
		buf := make([]byte, zx.FrameW*zx.FrameH*4)
		tick := time.NewTicker(20 * time.Millisecond)
		defer tick.Stop()
		frame := 0
		flash := false
		for {
			select {
			case <-rt.frameStop:
				return
			case <-tick.C:
				frame++
				toggled := false
				if frame%16 == 0 {
					flash = !flash
					toggled = true
				}
				if rt.S.TakeDirty() || toggled {
					rt.S.Render(buf, flash)
					rt.Disp.Present(buf)
				}
			}
		}
	}()
}

func (rt *RT) StopFrames() {
	if rt.frameStop != nil {
		close(rt.frameStop)
		rt.frameWG.Wait()
		rt.frameStop = nil
	}
}
