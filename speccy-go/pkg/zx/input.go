package zx

import "sync"

// ZXKey identifies one of the 40 keys of the ZX Spectrum keyboard.
type ZXKey uint8

const (
	KNone ZXKey = iota
	K1
	K2
	K3
	K4
	K5
	K6
	K7
	K8
	K9
	K0
	KQ
	KW
	KE
	KR
	KT
	KY
	KU
	KI
	KO
	KP
	KA
	KS
	KD
	KF
	KG
	KH
	KJ
	KK
	KL
	KEnter
	KCS // caps shift
	KZ
	KX
	KC
	KV
	KB
	KN
	KM
	KSS // symbol shift
	KSpace
	kMaxKey
	// KQuit is a host-only pseudo key (F10) used to leave the shell.
	KQuit
)

// Event is one logical key transition. Key may be KNone when only a
// modifier changed. CS/SS reflect the modifier state at the time of the
// event (including modifiers that are part of the same host key, e.g. a
// host arrow key arriving as CS+7).
type Event struct {
	Key  ZXKey
	CS   bool
	SS   bool
	Down bool
}

// Matrix tracks which ZX keys are currently held. Host keys can map to
// combinations, so keys are reference counted.
type Matrix struct {
	mu   sync.Mutex
	held [int(kMaxKey) + 1]int
}

func (m *Matrix) press(keys []ZXKey) {
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, k := range keys {
		if int(k) < len(m.held) {
			m.held[k]++
		}
	}
}

func (m *Matrix) release(keys []ZXKey) {
	m.mu.Lock()
	defer m.mu.Unlock()
	for _, k := range keys {
		if int(k) < len(m.held) && m.held[k] > 0 {
			m.held[k]--
		}
	}
}

// Down reports whether a key is currently held.
func (m *Matrix) Down(k ZXKey) bool {
	m.mu.Lock()
	defer m.mu.Unlock()
	return int(k) < len(m.held) && m.held[k] > 0
}

// FirstDown returns the first held non-modifier key (scan order: digits,
// letters, enter, space) or KNone.
func (m *Matrix) FirstDown() ZXKey {
	m.mu.Lock()
	defer m.mu.Unlock()
	for k := K1; k < kMaxKey; k++ {
		if k == KCS || k == KSS {
			continue
		}
		if m.held[k] > 0 {
			return k
		}
	}
	return KNone
}

// Reset releases everything (used when the input device is reopened).
func (m *Matrix) Reset() {
	m.mu.Lock()
	defer m.mu.Unlock()
	for i := range m.held {
		m.held[i] = 0
	}
}

// Source delivers key events and exposes the live key matrix.
type Source interface {
	Events() <-chan Event
	Matrix() *Matrix
	Close()
}

// ScriptSource is an in-memory Source used by tests and by the shell to
// inject synthetic key presses.
type ScriptSource struct {
	ch     chan Event
	matrix Matrix
}

func NewScriptSource(buffer int) *ScriptSource {
	return &ScriptSource{ch: make(chan Event, buffer)}
}

func (s *ScriptSource) Events() <-chan Event { return s.ch }
func (s *ScriptSource) Matrix() *Matrix      { return &s.matrix }
func (s *ScriptSource) Close()               { close(s.ch) }

// Push injects a full press+release of a key with the given modifiers.
func (s *ScriptSource) Push(key ZXKey, cs, ss bool) {
	var mods []ZXKey
	if cs {
		mods = append(mods, KCS)
	}
	if ss {
		mods = append(mods, KSS)
	}
	s.matrix.press(mods)
	s.matrix.press([]ZXKey{key})
	s.ch <- Event{Key: key, CS: cs, SS: ss, Down: true}
	s.matrix.release([]ZXKey{key})
	s.ch <- Event{Key: key, CS: cs, SS: ss, Down: false}
	s.matrix.release(mods)
}
