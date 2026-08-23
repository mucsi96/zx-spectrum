package zx

import (
	"fmt"
	"os"
)

// Display presents rendered 320x240 RGBA frames to the user.
type Display interface {
	// Present shows one frame. src is FrameW*FrameH*4 bytes of RGBA.
	Present(src []byte)
	Close()
}

// OpenDisplay opens the display selected by kind: "fb" (Linux
// framebuffer), "headless" (no output) or "auto" (fb if available,
// otherwise headless).
func OpenDisplay(kind string) (Display, error) {
	switch kind {
	case "", "auto":
		if d, err := OpenFramebuffer(fbDevice()); err == nil {
			return d, nil
		}
		return &HeadlessDisplay{}, nil
	case "fb":
		return OpenFramebuffer(fbDevice())
	case "headless":
		return &HeadlessDisplay{}, nil
	}
	return nil, fmt.Errorf("unbekannte Anzeige: %q", kind)
}

func fbDevice() string {
	if d := os.Getenv("SPECCY_FB"); d != "" {
		return d
	}
	return "/dev/fb0"
}

// HeadlessDisplay swallows frames; used by tests and generated programs
// running under test.
type HeadlessDisplay struct {
	Frames int
}

func (h *HeadlessDisplay) Present(src []byte) { h.Frames++ }
func (h *HeadlessDisplay) Close()             {}
