//go:build !linux

package zx

import "errors"

type EvdevSource struct{ matrix Matrix }

func OpenEvdev() (*EvdevSource, error) {
	return nil, errors.New("evdev gibt es nur unter Linux")
}

func (s *EvdevSource) Events() <-chan Event  { return nil }
func (s *EvdevSource) Matrix() *Matrix       { return &s.matrix }
func (s *EvdevSource) DeviceNames() []string { return nil }
func (s *EvdevSource) Close()                {}
