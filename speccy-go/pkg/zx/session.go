package zx

import (
	"fmt"
	"os"
	"os/exec"
)

// ChildRunner is implemented by input sources that manage running a
// child program themselves (terminal mode forwards stdin through a
// pipe instead of releasing the device).
type ChildRunner interface {
	RunChild(cmd *exec.Cmd) error
}

// OpenSession opens display and keyboard together for the given mode:
//
//	fb        Linux framebuffer + evdev (the Raspberry Pi console)
//	term      ANSI terminal + raw stdin (WSL2, SSH, any terminal)
//	headless  no output, no input (tests)
//	auto      fb if framebuffer and keyboard are available, else term
//	          if stdout is a terminal, else an error
//
// It returns the resolved mode so callers can hand it to child
// programs. The input Source is nil in headless mode.
func OpenSession(kind string, scr *Screen) (Display, Source, string, error) {
	switch kind {
	case "headless":
		return &HeadlessDisplay{}, nil, "headless", nil
	case "fb":
		disp, err := OpenFramebuffer(fbDevice())
		if err != nil {
			return nil, nil, "", err
		}
		src, err := OpenEvdev()
		if err != nil {
			disp.Close()
			return nil, nil, "", err
		}
		return disp, src, "fb", nil
	case "term":
		t, err := NewTermIO(scr)
		if err != nil {
			return nil, nil, "", err
		}
		return t, t.Source(), "term", nil
	case "", "auto":
		if disp, err := OpenFramebuffer(fbDevice()); err == nil {
			if src, err2 := OpenEvdev(); err2 == nil {
				return disp, src, "fb", nil
			}
			disp.Close()
		}
		if StdoutIsTerminal() {
			t, err := NewTermIO(scr)
			if err == nil {
				return t, t.Source(), "term", nil
			}
		}
		return nil, nil, "", fmt.Errorf(
			"weder Framebuffer+Tastatur noch ein Terminal gefunden (SPECCY_DISPLAY=fb|term|headless setzen, 'speccy doctor' hilft)")
	}
	return nil, nil, "", fmt.Errorf("unbekannte Anzeige: %q", kind)
}

// RunningUnderWSL reports whether this is Windows Subsystem for Linux.
func RunningUnderWSL() bool {
	if os.Getenv("WSL_DISTRO_NAME") != "" {
		return true
	}
	b, err := os.ReadFile("/proc/sys/kernel/osrelease")
	if err != nil {
		return false
	}
	s := string(b)
	for i := 0; i+9 <= len(s); i++ {
		if eqFold(s[i:i+9], "microsoft") {
			return true
		}
	}
	return false
}

func eqFold(a, b string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := 0; i < len(a); i++ {
		ca, cb := a[i], b[i]
		if ca >= 'A' && ca <= 'Z' {
			ca += 32
		}
		if cb >= 'A' && cb <= 'Z' {
			cb += 32
		}
		if ca != cb {
			return false
		}
	}
	return true
}
