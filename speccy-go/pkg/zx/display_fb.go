//go:build linux

package zx

import (
	"encoding/binary"
	"fmt"
	"os"
	"syscall"
	"unsafe"
)

// FBDisplay renders to the Linux framebuffer (/dev/fb0), which is how the
// runtime gets a fullscreen, X-free picture on the Raspberry Pi console.
type FBDisplay struct {
	f          *os.File
	mem        []byte
	tty        *os.File
	xres       int
	yres       int
	bpp        int // bytes per pixel
	stride     int // bytes per framebuffer line
	scale      int
	offX       int
	offY       int
	rOff, rLen uint32
	gOff, gLen uint32
	bOff, bLen uint32
	rowBuf     []byte
	cleared    bool
}

const (
	ioctlFBVarInfo = 0x4600 // FBIOGET_VSCREENINFO
	ioctlFBFixInfo = 0x4602 // FBIOGET_FSCREENINFO
	ioctlKDSetMode = 0x4B3A // KDSETMODE
	kdText         = 0x00
	kdGraphics     = 0x01
)

func ioctlPtr(fd uintptr, req uintptr, arg unsafe.Pointer) error {
	_, _, errno := syscall.Syscall(syscall.SYS_IOCTL, fd, req, uintptr(arg))
	if errno != 0 {
		return errno
	}
	return nil
}

func ioctlInt(fd uintptr, req uintptr, arg uintptr) error {
	_, _, errno := syscall.Syscall(syscall.SYS_IOCTL, fd, req, arg)
	if errno != 0 {
		return errno
	}
	return nil
}

// OpenFramebuffer opens the framebuffer device and puts the console into
// graphics mode (best effort).
func OpenFramebuffer(dev string) (*FBDisplay, error) {
	f, err := os.OpenFile(dev, os.O_RDWR, 0)
	if err != nil {
		return nil, fmt.Errorf("framebuffer %s: %w", dev, err)
	}
	var varInfo [160]byte
	if err := ioctlPtr(f.Fd(), ioctlFBVarInfo, unsafe.Pointer(&varInfo[0])); err != nil {
		f.Close()
		return nil, fmt.Errorf("FBIOGET_VSCREENINFO: %w", err)
	}
	u32 := func(off int) uint32 { return binary.LittleEndian.Uint32(varInfo[off:]) }
	xres, yres := int(u32(0)), int(u32(4))
	bitsPP := int(u32(24))
	d := &FBDisplay{
		f: f, xres: xres, yres: yres, bpp: (bitsPP + 7) / 8,
		rOff: u32(32), rLen: u32(36),
		gOff: u32(44), gLen: u32(48),
		bOff: u32(56), bLen: u32(60),
	}
	if d.bpp != 2 && d.bpp != 4 {
		f.Close()
		return nil, fmt.Errorf("framebuffer: %d bpp wird nicht unterstuetzt", bitsPP)
	}

	var fixInfo [128]byte
	if err := ioctlPtr(f.Fd(), ioctlFBFixInfo, unsafe.Pointer(&fixInfo[0])); err != nil {
		f.Close()
		return nil, fmt.Errorf("FBIOGET_FSCREENINFO: %w", err)
	}
	// line_length offset differs between 32- and 64-bit kernels because
	// smem_start is an unsigned long.
	llOff := 44
	if unsafe.Sizeof(uintptr(0)) == 8 {
		llOff = 48
	}
	d.stride = int(binary.LittleEndian.Uint32(fixInfo[llOff:]))
	if d.stride < xres*d.bpp {
		d.stride = xres * d.bpp
	}

	size := d.stride * yres
	mem, err := syscall.Mmap(int(f.Fd()), 0, size, syscall.PROT_READ|syscall.PROT_WRITE, syscall.MAP_SHARED)
	if err != nil {
		f.Close()
		return nil, fmt.Errorf("mmap framebuffer: %w", err)
	}
	d.mem = mem

	d.scale = min(xres/FrameW, yres/FrameH)
	if d.scale < 1 {
		d.scale = 1
	}
	if s := os.Getenv("SPECCY_SCALE"); s != "" {
		var n int
		if _, err := fmt.Sscanf(s, "%d", &n); err == nil && n >= 1 && n*FrameW <= xres && n*FrameH <= yres {
			d.scale = n
		}
	}
	d.offX = (xres - FrameW*d.scale) / 2
	d.offY = (yres - FrameH*d.scale) / 2
	d.rowBuf = make([]byte, FrameW*d.scale*d.bpp)

	// Console to graphics mode so the text cursor stops blinking over us.
	for _, tty := range []string{"/dev/tty", "/dev/tty0"} {
		if t, err := os.OpenFile(tty, os.O_RDWR, 0); err == nil {
			if ioctlInt(t.Fd(), ioctlKDSetMode, kdGraphics) == nil {
				d.tty = t
				break
			}
			t.Close()
		}
	}
	return d, nil
}

func (d *FBDisplay) pixel(r, g, b byte) uint32 {
	v := uint32(r) >> (8 - d.rLen) << d.rOff
	v |= uint32(g) >> (8 - d.gLen) << d.gOff
	v |= uint32(b) >> (8 - d.bLen) << d.bOff
	return v
}

// Present scales the 320x240 RGBA frame to the framebuffer.
func (d *FBDisplay) Present(src []byte) {
	if !d.cleared {
		for i := range d.mem {
			d.mem[i] = 0
		}
		d.cleared = true
	}
	for y := 0; y < FrameH; y++ {
		// Build one scaled row in the framebuffer's pixel format.
		so := y * FrameW * 4
		bo := 0
		for x := 0; x < FrameW; x++ {
			px := d.pixel(src[so], src[so+1], src[so+2])
			so += 4
			for s := 0; s < d.scale; s++ {
				if d.bpp == 4 {
					binary.LittleEndian.PutUint32(d.rowBuf[bo:], px)
					bo += 4
				} else {
					binary.LittleEndian.PutUint16(d.rowBuf[bo:], uint16(px))
					bo += 2
				}
			}
		}
		base := (d.offY+y*d.scale)*d.stride + d.offX*d.bpp
		for s := 0; s < d.scale; s++ {
			off := base + s*d.stride
			if off+len(d.rowBuf) <= len(d.mem) {
				copy(d.mem[off:], d.rowBuf)
			}
		}
	}
}

func (d *FBDisplay) Close() {
	if d.tty != nil {
		ioctlInt(d.tty.Fd(), ioctlKDSetMode, kdText)
		d.tty.Close()
		d.tty = nil
	}
	if d.mem != nil {
		syscall.Munmap(d.mem)
		d.mem = nil
	}
	if d.f != nil {
		d.f.Close()
		d.f = nil
	}
}

// Info returns a human-readable description for `speccy doctor`.
func (d *FBDisplay) Info() string {
	return fmt.Sprintf("%dx%d, %d Bit, Zeilenlaenge %d, Skalierung %dx",
		d.xres, d.yres, d.bpp*8, d.stride, d.scale)
}
