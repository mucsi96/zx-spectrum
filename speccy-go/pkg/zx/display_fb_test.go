//go:build linux

package zx

import "testing"

// Present is exercised against a fake framebuffer memory so the pixel
// packing and scaling are proven without hardware.
func testFrame() []byte {
	src := make([]byte, FrameW*FrameH*4)
	set := func(x, y int, r, g, b byte) {
		o := (y*FrameW + x) * 4
		src[o], src[o+1], src[o+2], src[o+3] = r, g, b, 0xFF
	}
	set(0, 0, 0xFF, 0x00, 0x00) // red top-left
	set(1, 0, 0x00, 0xFF, 0x00) // green next to it
	return src
}

func TestFBPresent32bpp(t *testing.T) {
	d := &FBDisplay{
		xres: FrameW, yres: FrameH, bpp: 4, stride: FrameW * 4, scale: 1,
		// XRGB8888 little endian: blue at bit 0, green 8, red 16.
		rOff: 16, rLen: 8, gOff: 8, gLen: 8, bOff: 0, bLen: 8,
		mem:    make([]byte, FrameW*FrameH*4),
		rowBuf: make([]byte, FrameW*4),
	}
	d.Present(testFrame())
	// red pixel: B=0 G=0 R=FF
	if d.mem[0] != 0 || d.mem[1] != 0 || d.mem[2] != 0xFF {
		t.Fatalf("rot: % x", d.mem[0:4])
	}
	// green pixel next to it
	if d.mem[4] != 0 || d.mem[5] != 0xFF || d.mem[6] != 0 {
		t.Fatalf("gruen: % x", d.mem[4:8])
	}
}

func TestFBPresent16bppScaled(t *testing.T) {
	scale := 2
	stride := FrameW * scale * 2
	d := &FBDisplay{
		xres: FrameW * scale, yres: FrameH * scale, bpp: 2, stride: stride, scale: scale,
		// RGB565
		rOff: 11, rLen: 5, gOff: 5, gLen: 6, bOff: 0, bLen: 5,
		mem:    make([]byte, stride*FrameH*scale),
		rowBuf: make([]byte, FrameW*scale*2),
	}
	d.Present(testFrame())
	// red 0xFF -> 5 bits -> 0xF800; doubled horizontally and vertically.
	want := []byte{0x00, 0xF8}
	for _, off := range []int{0, 2, stride, stride + 2} {
		if d.mem[off] != want[0] || d.mem[off+1] != want[1] {
			t.Fatalf("rot bei %d: % x", off, d.mem[off:off+2])
		}
	}
	// green starts after 2 scaled pixels: 0xFF -> 6 bits -> 0x07E0.
	if d.mem[4] != 0xE0 || d.mem[5] != 0x07 {
		t.Fatalf("gruen: % x", d.mem[4:6])
	}
}
