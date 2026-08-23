package zxrt

import (
	"encoding/gob"
	"os"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

// Dump is the full display + print state handed between the shell and a
// compiled program, so the screen carries over seamlessly.
type Dump struct {
	Screen                zx.ScreenDump
	AtRow, AtCol          int
	PermInk, PermPaper    byte
	PermBright, PermFlash byte
	PermOver, PermInverse bool
	LastX, LastY          float64
}

func (rt *RT) SaveDump(path string) error {
	if path == "" {
		return nil
	}
	d := Dump{
		Screen: *rt.S.Dump(),
		AtRow:  rt.atRow, AtCol: rt.atCol,
		PermInk: rt.permInk, PermPaper: rt.permPaper,
		PermBright: rt.permBright, PermFlash: rt.permFlash,
		PermOver: rt.permOver, PermInverse: rt.permInverse,
		LastX: rt.lastX, LastY: rt.lastY,
	}
	tmp := path + ".tmp"
	f, err := os.Create(tmp)
	if err != nil {
		return err
	}
	if err := gob.NewEncoder(f).Encode(&d); err != nil {
		f.Close()
		return err
	}
	if err := f.Close(); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}

func (rt *RT) LoadDump(path string) bool {
	if path == "" {
		return false
	}
	f, err := os.Open(path)
	if err != nil {
		return false
	}
	defer f.Close()
	var d Dump
	if err := gob.NewDecoder(f).Decode(&d); err != nil {
		return false
	}
	rt.S.Restore(&d.Screen)
	rt.atRow, rt.atCol = d.AtRow, d.AtCol
	rt.permInk, rt.permPaper = d.PermInk, d.PermPaper
	rt.permBright, rt.permFlash = d.PermBright, d.PermFlash
	rt.permOver, rt.permInverse = d.PermOver, d.PermInverse
	rt.lastX, rt.lastY = d.LastX, d.LastY
	return true
}
