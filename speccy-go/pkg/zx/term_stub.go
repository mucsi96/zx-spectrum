//go:build !linux

package zx

import (
	"errors"
	"os"
	"os/exec"
)

// TermIO is only available on Linux (raw mode uses Linux termios).
type TermIO struct{}

func NewTermIO(scr *Screen) (*TermIO, error) {
	return nil, errors.New("Terminal-Modus gibt es nur unter Linux")
}

func NewTermIOForTest(scr *Screen, in, out *os.File) *TermIO { return &TermIO{} }

func (t *TermIO) Present(src []byte)           {}
func (t *TermIO) Close()                       {}
func (t *TermIO) Info() string                 { return "nicht verfuegbar" }
func (t *TermIO) Source() Source               { return nil }
func (t *TermIO) RunChild(cmd *exec.Cmd) error { return cmd.Run() }

// StdoutIsTerminal is a stub off Linux.
func StdoutIsTerminal() bool { return false }
