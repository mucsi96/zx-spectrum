package shell

import (
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strings"

	speccygo "github.com/mucsi96/zx-spectrum/speccy-go"
)

const childModule = "speccyrun"

// Builder turns generated Go source into a runnable binary. The child
// module lives in the cache dir and embeds its own copy of the runtime,
// so builds work offline and the Go build cache keeps them fast.
type Builder struct {
	Dir   string // module directory, e.g. ~/.cache/speccy-go/run
	GoBin string
}

func NewBuilder(dir string) *Builder {
	gb := os.Getenv("SPECCY_GO")
	if gb == "" {
		if p, err := exec.LookPath("go"); err == nil {
			gb = p
		}
	}
	return &Builder{Dir: dir, GoBin: gb}
}

// Ensure materialises the embedded runtime sources into the child module
// (once per runtime version).
func (b *Builder) Ensure() error {
	if b.GoBin == "" {
		return fmt.Errorf("das Programm 'go' fehlt (Go-Werkzeuge installieren)")
	}
	files := map[string]string{}
	sum := sha256.New()
	for _, dir := range []string{"pkg/zx", "pkg/zxrt"} {
		entries, err := speccygo.RuntimeSrc.ReadDir(dir)
		if err != nil {
			return err
		}
		names := make([]string, 0, len(entries))
		for _, e := range entries {
			if strings.HasSuffix(e.Name(), "_test.go") {
				continue
			}
			names = append(names, e.Name())
		}
		sort.Strings(names)
		for _, name := range names {
			data, err := speccygo.RuntimeSrc.ReadFile(dir + "/" + name)
			if err != nil {
				return err
			}
			src := strings.ReplaceAll(string(data),
				"github.com/mucsi96/zx-spectrum/speccy-go/pkg/", childModule+"/")
			rel := filepath.Join(strings.TrimPrefix(dir, "pkg/"), name)
			files[rel] = src
			sum.Write([]byte(name))
			sum.Write([]byte(src))
		}
	}
	files["go.mod"] = "module " + childModule + "\n\ngo 1.21\n"
	sum.Write([]byte(files["go.mod"]))
	version := hex.EncodeToString(sum.Sum(nil))

	marker := filepath.Join(b.Dir, ".runtime-version")
	if v, err := os.ReadFile(marker); err == nil && string(v) == version {
		return nil
	}
	for rel, content := range files {
		path := filepath.Join(b.Dir, rel)
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			return err
		}
		if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
			return err
		}
	}
	return os.WriteFile(marker, []byte(version), 0o644)
}

// Build writes the generated main.go and compiles it. On failure the
// compiler output lands in build.log and err describes it briefly.
func (b *Builder) Build(mainSrc string) (bin string, err error) {
	if err := b.Ensure(); err != nil {
		return "", err
	}
	if err := os.WriteFile(filepath.Join(b.Dir, "main.go"), []byte(mainSrc), 0o644); err != nil {
		return "", err
	}
	bin = filepath.Join(b.Dir, "prog")
	cmd := exec.Command(b.GoBin, "build", "-o", bin, ".")
	cmd.Dir = b.Dir
	cmd.Env = append(os.Environ(),
		"GOPROXY=off",
		"GOFLAGS=-mod=mod",
		"GOTOOLCHAIN=local",
		"GO111MODULE=on",
	)
	out, err := cmd.CombinedOutput()
	logPath := filepath.Join(b.Dir, "build.log")
	os.WriteFile(logPath, out, 0o644)
	if err != nil {
		return "", fmt.Errorf("Go-Uebersetzung fehlgeschlagen (siehe %s)", logPath)
	}
	return bin, nil
}
