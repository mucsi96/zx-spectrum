package zxrt

import (
	"fmt"
	"os"
	"strings"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// Main is the entry point of every transpiled program. Environment:
//
//	SPECCY_DISPLAY       fb | headless | auto (default auto)
//	SPECCY_NOINPUT=1     do not open the keyboard (test runs)
//	SPECCY_DUMP=path     screen state handed over from/back to the shell
//	SPECCY_VARS=path     persisted variables
//	SPECCY_CLEAR=1       clear variables first (RUN does this)
//	SPECCY_RUNCLS=1      clear the screen first (RUN does this)
//	SPECCY_REPORT=path   where to write the final report line
//	SPECCY_INPUT=path    scripted INPUT lines (tests)
//	SPECCY_MUTE=1        no sound
func Main(program func(*RT)) {
	screen := zx.NewScreen()
	kind := os.Getenv("SPECCY_DISPLAY")
	disp, in, _, err := zx.OpenSession(kind, screen)
	if err != nil && kind == "fb" {
		// A framebuffer without a readable keyboard still runs the
		// program (just without INKEY$/BREAK).
		fbDev := os.Getenv("SPECCY_FB")
		if fbDev == "" {
			fbDev = "/dev/fb0"
		}
		if fb, err2 := zx.OpenFramebuffer(fbDev); err2 == nil {
			disp, in, err = fb, nil, nil
		}
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "Anzeige:", err)
		os.Exit(2)
	}
	defer disp.Close()
	if os.Getenv("SPECCY_NOINPUT") == "1" && in != nil {
		in.Close()
		in = nil
	}
	if in != nil {
		defer in.Close()
	}

	beeper := zx.NewBeeper()
	if os.Getenv("SPECCY_MUTE") == "1" {
		beeper.Mute = true
	}

	varsPath := os.Getenv("SPECCY_VARS")
	vars := LoadVarStore(varsPath)
	if os.Getenv("SPECCY_CLEAR") == "1" {
		vars = NewVarStore()
	}

	rt := New(screen, disp, in, beeper, vars)

	dumpPath := os.Getenv("SPECCY_DUMP")
	if !rt.LoadDump(dumpPath) {
		rt.Cls()
	}
	if os.Getenv("SPECCY_RUNCLS") == "1" {
		rt.S.SetBorder(7)
		rt.permInk, rt.permPaper = 0, 7
		rt.permBright, rt.permFlash = 0, 0
		rt.permOver, rt.permInverse = false, false
		rt.Cls()
	}
	if script := os.Getenv("SPECCY_INPUT"); script != "" {
		if b, err := os.ReadFile(script); err == nil {
			lines := strings.Split(strings.ReplaceAll(string(b), "\r\n", "\n"), "\n")
			rt.SetScriptInput(lines)
		}
	}

	rt.StartFrames()
	report := runProgram(rt, program)
	rt.StopFrames()

	// One last frame so the final state is on screen.
	buf := make([]byte, zx.FrameW*zx.FrameH*4)
	rt.S.Render(buf, false)
	disp.Present(buf)

	rt.SaveDump(dumpPath)
	vars.Save(varsPath)

	line, stmt := rt.Where()
	text := FormatReport(report, line, stmt)
	if path := os.Getenv("SPECCY_REPORT"); path != "" {
		os.WriteFile(path, []byte(text), 0o644)
		return
	}
	// Standalone run (no shell): show the report and wait for a key.
	rt.lower = lowerState{paint: zx.Paint{Ink: 0, Paper: 7, Bright: 8, Flash: 8}}
	rt.lower.prompt = []rune(text)
	rt.renderLower(nil, -1, 0)
	rt.S.Render(buf, false)
	disp.Present(buf)
	if in != nil {
		rt.Pause(0)
	}
}

func runProgram(rt *RT, program func(*RT)) (report *Report) {
	defer func() {
		if r := recover(); r != nil {
			if rep, ok := r.(*Report); ok {
				report = rep
				return
			}
			report = &Report{Code: "?", Msg: fmt.Sprintf("interner Fehler: %v", r)}
		}
	}()
	program(rt)
	return &Report{Code: "0", Msg: reportTexts["0"]}
}
