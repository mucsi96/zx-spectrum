// Package speccygo embeds the runtime source code so the shell can
// materialise a fully self-contained Go module for every transpiled
// program — no network, no external dependencies, fast builds on a Pi.
package speccygo

import "embed"

//go:embed pkg/zx/*.go pkg/zxrt/*.go
var RuntimeSrc embed.FS

// Version of the environment (shown at boot).
const Version = "1.0"
