//go:build linux

package zx

import (
	"encoding/binary"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"sync"
	"syscall"
	"unsafe"
)

// EvdevSource reads Linux input events straight from the keyboard
// device(s). It works by physical key position (scancode), so the ZX
// layout matches whatever stickers are on the keys — the host keyboard
// layout is irrelevant.
type EvdevSource struct {
	files  []*os.File
	names  []string
	ch     chan Event
	matrix Matrix
	wg     sync.WaitGroup
	once   sync.Once
}

const (
	evKey     = 1
	eviocgrab = 0x40044590 // EVIOCGRAB
	keyABit   = 30         // KEY_A
)

// hostMap translates Linux key codes (physical positions) to ZX key combos.
var hostMap = map[uint16][]ZXKey{
	2: {K1}, 3: {K2}, 4: {K3}, 5: {K4}, 6: {K5},
	7: {K6}, 8: {K7}, 9: {K8}, 10: {K9}, 11: {K0},
	16: {KQ}, 17: {KW}, 18: {KE}, 19: {KR}, 20: {KT},
	21: {KY}, 22: {KU}, 23: {KI}, 24: {KO}, 25: {KP},
	30: {KA}, 31: {KS}, 32: {KD}, 33: {KF}, 34: {KG},
	35: {KH}, 36: {KJ}, 37: {KK}, 38: {KL},
	44: {KZ}, 45: {KX}, 46: {KC}, 47: {KV}, 48: {KB}, 49: {KN}, 50: {KM},
	28: {KEnter}, 96: {KEnter},
	57: {KSpace},
	42: {KCS}, 54: {KCS}, // shift keys = caps shift
	29: {KSS}, 97: {KSS}, // ctrl keys = symbol shift
	56: {KSS}, 100: {KSS}, // alt keys = symbol shift
	51: {KSS}, 52: {KSS}, // , and . sit where the ZX symbol shift is
	58:  {KCS, K2}, // caps lock key = the ZX caps-lock chord
	14:  {KCS, K0}, // backspace = DELETE
	111: {KCS, K0}, // delete = DELETE
	103: {KCS, K7}, // arrows = the ZX cursor chords
	105: {KCS, K5},
	106: {KCS, K8},
	108: {KCS, K6},
	1:   {KCS, KSpace}, // Esc = BREAK
	68:  {KQuit},       // F10 leaves the shell (like Fuse)
}

// findKeyboards returns the event devices that look like keyboards.
func findKeyboards() []string {
	seen := map[string]bool{}
	var out []string
	add := func(p string) {
		r, err := filepath.EvalSymlinks(p)
		if err != nil {
			return
		}
		if !seen[r] {
			seen[r] = true
			out = append(out, r)
		}
	}
	for _, pat := range []string{"/dev/input/by-path/*-event-kbd", "/dev/input/by-id/*-event-kbd"} {
		m, _ := filepath.Glob(pat)
		sort.Strings(m)
		for _, p := range m {
			add(p)
		}
	}
	if len(out) > 0 {
		return out
	}
	// Fallback: scan for devices that report a KEY_A capability.
	m, _ := filepath.Glob("/dev/input/event*")
	sort.Strings(m)
	for _, p := range m {
		f, err := os.OpenFile(p, os.O_RDONLY, 0)
		if err != nil {
			continue
		}
		var bits [64]byte
		req := uintptr(2)<<30 | uintptr(len(bits))<<16 | uintptr('E')<<8 | uintptr(0x20+evKey)
		if ioctlPtr(f.Fd(), req, unsafe.Pointer(&bits[0])) == nil {
			if bits[keyABit/8]&(1<<(keyABit%8)) != 0 {
				add(p)
			}
		}
		f.Close()
	}
	return out
}

// OpenEvdev opens (and grabs) the keyboard devices. An explicit device
// can be forced with SPECCY_KEYBOARD=/dev/input/eventN.
func OpenEvdev() (*EvdevSource, error) {
	devs := findKeyboards()
	if forced := os.Getenv("SPECCY_KEYBOARD"); forced != "" {
		devs = []string{forced}
	}
	if len(devs) == 0 {
		return nil, fmt.Errorf("keine Tastatur unter /dev/input gefunden (Gruppe 'input' noetig?)")
	}
	s := &EvdevSource{ch: make(chan Event, 64)}
	for _, d := range devs {
		f, err := os.OpenFile(d, os.O_RDONLY|syscall.O_NONBLOCK, 0)
		if err != nil {
			continue
		}
		// Grab so keystrokes stop reaching the console shell behind us.
		ioctlInt(f.Fd(), eviocgrab, 1)
		s.files = append(s.files, f)
		s.names = append(s.names, d)
	}
	if len(s.files) == 0 {
		return nil, fmt.Errorf("Tastatur gefunden, aber nicht lesbar: %v (Gruppe 'input' noetig)", devs)
	}
	for _, f := range s.files {
		s.wg.Add(1)
		go s.reader(f)
	}
	return s, nil
}

func (s *EvdevSource) reader(f *os.File) {
	defer s.wg.Done()
	evSize := 16
	if unsafe.Sizeof(uintptr(0)) == 8 {
		evSize = 24
	}
	buf := make([]byte, evSize*32)
	for {
		n, err := f.Read(buf)
		if err != nil {
			return
		}
		for off := 0; off+evSize <= n; off += evSize {
			typ := binary.LittleEndian.Uint16(buf[off+evSize-8:])
			code := binary.LittleEndian.Uint16(buf[off+evSize-6:])
			value := int32(binary.LittleEndian.Uint32(buf[off+evSize-4:]))
			if typ != evKey {
				continue
			}
			s.handleKey(code, value)
		}
	}
}

func (s *EvdevSource) handleKey(code uint16, value int32) {
	combo, ok := hostMap[code]
	if !ok {
		return
	}
	primary := KNone
	comboCS, comboSS := false, false
	for _, k := range combo {
		switch k {
		case KCS:
			comboCS = true
		case KSS:
			comboSS = true
		default:
			primary = k
		}
	}
	switch value {
	case 1: // press
		s.matrix.press(combo)
	case 0: // release
		s.matrix.release(combo)
	case 2: // autorepeat: emit another down event, matrix unchanged
	default:
		return
	}
	ev := Event{
		Key:  primary,
		CS:   comboCS || s.matrix.Down(KCS),
		SS:   comboSS || s.matrix.Down(KSS),
		Down: value != 0,
	}
	select {
	case s.ch <- ev:
	default: // never block the reader on a full queue
	}
}

func (s *EvdevSource) Events() <-chan Event { return s.ch }
func (s *EvdevSource) Matrix() *Matrix      { return &s.matrix }

// DeviceNames lists the opened devices (for `speccy doctor`).
func (s *EvdevSource) DeviceNames() []string { return s.names }

func (s *EvdevSource) Close() {
	s.once.Do(func() {
		for _, f := range s.files {
			ioctlInt(f.Fd(), eviocgrab, 0)
			f.Close()
		}
		s.wg.Wait()
		close(s.ch)
		s.matrix.Reset()
	})
}
