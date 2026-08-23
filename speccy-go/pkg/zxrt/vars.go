package zxrt

import (
	"encoding/gob"
	"os"
)

// VarStore persists BASIC variables between runs, so that
//
//	LET a=5   (direct command, compiled and run)
//	PRINT a   (another direct command)
//
// behaves like on the real machine. RUN clears it, like the original.
type VarStore struct {
	Nums    map[string]float64
	Strs    map[string]string
	NumArrs map[string]*NumArr
	StrArrs map[string]*StrArr
}

func NewVarStore() *VarStore {
	return &VarStore{
		Nums:    map[string]float64{},
		Strs:    map[string]string{},
		NumArrs: map[string]*NumArr{},
		StrArrs: map[string]*StrArr{},
	}
}

func LoadVarStore(path string) *VarStore {
	vs := NewVarStore()
	if path == "" {
		return vs
	}
	f, err := os.Open(path)
	if err != nil {
		return vs
	}
	defer f.Close()
	var loaded VarStore
	if err := gob.NewDecoder(f).Decode(&loaded); err != nil {
		return vs
	}
	if loaded.Nums == nil {
		loaded.Nums = map[string]float64{}
	}
	if loaded.Strs == nil {
		loaded.Strs = map[string]string{}
	}
	if loaded.NumArrs == nil {
		loaded.NumArrs = map[string]*NumArr{}
	}
	if loaded.StrArrs == nil {
		loaded.StrArrs = map[string]*StrArr{}
	}
	return &loaded
}

func (vs *VarStore) Save(path string) error {
	if path == "" {
		return nil
	}
	tmp := path + ".tmp"
	f, err := os.Create(tmp)
	if err != nil {
		return err
	}
	if err := gob.NewEncoder(f).Encode(vs); err != nil {
		f.Close()
		return err
	}
	if err := f.Close(); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}
