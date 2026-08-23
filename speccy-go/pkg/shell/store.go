package shell

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/basic"
)

// Store holds the current program and the saved programs on disk
// (~/Speccy/Programme/NAME.bas, plain text, one "NN statement" per line).
type Store struct {
	dir   string // e.g. ~/Speccy
	lines map[int]*basic.Line
}

func NewStore(dir string) (*Store, error) {
	s := &Store{dir: dir, lines: map[int]*basic.Line{}}
	if err := os.MkdirAll(s.ProgramDir(), 0o755); err != nil {
		return nil, err
	}
	if err := os.MkdirAll(s.TrashDir(), 0o755); err != nil {
		return nil, err
	}
	return s, nil
}

func (s *Store) ProgramDir() string { return filepath.Join(s.dir, "Programme") }
func (s *Store) TrashDir() string   { return filepath.Join(s.dir, "Papierkorb") }

func (s *Store) autosavePath() string {
	return filepath.Join(s.ProgramDir(), ".autosave.bas")
}

// Set stores a program line.
func (s *Store) Set(num int, src string, stmts []basic.Stmt) {
	s.lines[num] = &basic.Line{Num: num, Src: src, Stmts: stmts}
	s.Autosave()
}

func (s *Store) Delete(num int) {
	delete(s.lines, num)
	s.Autosave()
}

func (s *Store) Get(num int) *basic.Line { return s.lines[num] }
func (s *Store) Len() int                { return len(s.lines) }

// Sorted returns the program lines in order.
func (s *Store) Sorted() []*basic.Line {
	out := make([]*basic.Line, 0, len(s.lines))
	for _, l := range s.lines {
		out = append(out, l)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Num < out[j].Num })
	return out
}

// Nums returns the sorted line numbers.
func (s *Store) Nums() []int {
	out := make([]int, 0, len(s.lines))
	for n := range s.lines {
		out = append(out, n)
	}
	sort.Ints(out)
	return out
}

func (s *Store) Clear() {
	s.lines = map[int]*basic.Line{}
}

// New implements NEW: the current program is kept as a safety copy.
func (s *Store) New() {
	if len(s.lines) > 0 {
		s.writeTo(filepath.Join(s.ProgramDir(), ".vor-NEW.bas"))
	}
	s.Clear()
	s.Autosave()
}

func (s *Store) text() string {
	var sb strings.Builder
	for _, l := range s.Sorted() {
		fmt.Fprintf(&sb, "%d %s\n", l.Num, l.Src)
	}
	return sb.String()
}

func (s *Store) writeTo(path string) error {
	return os.WriteFile(path, []byte(s.text()), 0o644)
}

// Autosave keeps the current program safe against power-off.
func (s *Store) Autosave() {
	s.writeTo(s.autosavePath())
}

// LoadAutosave restores the last session's program (best effort).
func (s *Store) LoadAutosave() {
	s.loadFile(s.autosavePath())
}

// cleanName validates a program name for SAVE/LOAD/ERASE.
func cleanName(name string) (string, error) {
	name = strings.TrimSpace(name)
	if name == "" || strings.ContainsAny(name, "/\\.") {
		return "", fmt.Errorf("F")
	}
	return name, nil
}

func (s *Store) path(name string) string {
	return filepath.Join(s.ProgramDir(), name+".bas")
}

// Save writes the program under the given name; a previous version is
// kept as NAME.bas.alt.
func (s *Store) Save(name string) error {
	n, err := cleanName(name)
	if err != nil {
		return err
	}
	p := s.path(n)
	if _, err := os.Stat(p); err == nil {
		os.Rename(p, p+".alt")
	}
	return s.writeTo(p)
}

// Load replaces the program with a saved one. It returns the number of
// lines it could not understand (they are skipped).
func (s *Store) Load(name string) (bad int, err error) {
	n, err := cleanName(name)
	if err != nil {
		return 0, err
	}
	if _, err := os.Stat(s.path(n)); err != nil {
		return 0, fmt.Errorf("R")
	}
	bad = s.loadFile(s.path(n))
	s.Autosave()
	return bad, nil
}

func (s *Store) loadFile(path string) (bad int) {
	data, err := os.ReadFile(path)
	if err != nil {
		return 0
	}
	s.Clear()
	for _, raw := range strings.Split(string(data), "\n") {
		raw = strings.TrimSpace(raw)
		if raw == "" {
			continue
		}
		i := 0
		for i < len(raw) && raw[i] >= '0' && raw[i] <= '9' {
			i++
		}
		if i == 0 {
			bad++
			continue
		}
		num := 0
		for _, c := range raw[:i] {
			num = num*10 + int(c-'0')
		}
		if num < 1 || num > 9999 {
			bad++
			continue
		}
		src := strings.TrimSpace(raw[i:])
		stmts, err := basic.ParseStmts(src, false)
		if err != nil {
			bad++
			continue
		}
		s.lines[num] = &basic.Line{Num: num, Src: src, Stmts: stmts}
	}
	return bad
}

// Erase moves a saved program into the wastebasket.
func (s *Store) Erase(name string) error {
	n, err := cleanName(name)
	if err != nil {
		return err
	}
	p := s.path(n)
	if _, err := os.Stat(p); err != nil {
		return fmt.Errorf("R")
	}
	return os.Rename(p, filepath.Join(s.TrashDir(), n+".bas"))
}

// Cat lists the saved program names.
func (s *Store) Cat() []string {
	entries, _ := os.ReadDir(s.ProgramDir())
	var out []string
	for _, e := range entries {
		name := e.Name()
		if strings.HasPrefix(name, ".") || !strings.HasSuffix(name, ".bas") {
			continue
		}
		out = append(out, strings.TrimSuffix(name, ".bas"))
	}
	sort.Strings(out)
	return out
}
