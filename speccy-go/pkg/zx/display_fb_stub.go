//go:build !linux

package zx

import "errors"

// FBDisplay is only available on Linux.
type FBDisplay struct{}

func OpenFramebuffer(dev string) (*FBDisplay, error) {
	return nil, errors.New("framebuffer gibt es nur unter Linux")
}

func (d *FBDisplay) Present(src []byte) {}
func (d *FBDisplay) Close()             {}
func (d *FBDisplay) Info() string       { return "nicht verfuegbar" }
