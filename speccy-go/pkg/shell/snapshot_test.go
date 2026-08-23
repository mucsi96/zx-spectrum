package shell

import (
	"image"
	"image/png"
	"os"
	"testing"

	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zxrt"
)

// TestSnapshot renders a frame to a PNG for eyeballing font and layout.
// Only active when SPECCY_SNAPSHOT names the output file.
func TestSnapshot(t *testing.T) {
	out := os.Getenv("SPECCY_SNAPSHOT")
	if out == "" {
		t.Skip("SPECCY_SNAPSHOT nicht gesetzt")
	}
	sh := newTestShell(t)
	typeText(sh, "10 ")
	press(sh, zx.KP, false, false) // PRINT
	typeText(sh, `"Hallo Welt! 0123456789"`)
	enter(sh)
	typeText(sh, "20 ")
	press(sh, zx.KU, false, false) // IF
	typeText(sh, "a<10 ")
	press(sh, zx.KG, false, true)  // THEN
	press(sh, zx.KG, false, false) // GO TO
	typeText(sh, "10")
	enter(sh)
	typeText(sh, "30 ")
	press(sh, zx.KE, false, false) // REM
	typeText(sh, "das ist ein Kommentar")
	enter(sh)
	typeText(sh, "40 ")
	press(sh, zx.KW, false, false) // DRAW
	typeText(sh, "100,100")
	enter(sh)
	// Some direct output with colours and block graphics.
	rt := zxrt.New(sh.scr, &zx.HeadlessDisplay{}, nil, nil, zxrt.NewVarStore())
	rt.SetPrintPos(8, 0)
	rt.Print(zxrt.PColor("INK", 2), zxrt.PStr("ROT "),
		zxrt.PColor("INK", 4), zxrt.PStr("GRUEN "),
		zxrt.PColor("INK", 1), zxrt.PColor("BRIGHT", 1), zxrt.PStr("BLAU HELL"))
	blocks := ""
	for b := 1; b < 16; b++ {
		blocks += string(zx.BlockRune(b))
	}
	rt.Print(zxrt.PStr(blocks))
	rt.Print(zxrt.PStr("abcdefghijklmnopqrstuvwxyz"))
	rt.Print(zxrt.PStr("ABCDEFGHIJKLMNOPQRSTUVWXYZ"))
	rt.Print(zxrt.PStr("!\"#$%&'()*+,-./:;<=>?@[]^_{}~"))
	rt.Print(zxrt.PStr("£ © " + string(zx.UDGRuneBase)))
	// Editor line with a pending edit.
	typeText(sh, "50 ")
	press(sh, zx.KP, false, false)

	sh.scr.SetBorder(5)
	buf := make([]byte, zx.FrameW*zx.FrameH*4)
	sh.scr.Render(buf, false)
	img := image.NewRGBA(image.Rect(0, 0, zx.FrameW, zx.FrameH))
	copy(img.Pix, buf)
	// Scale x3 for easier viewing.
	big := image.NewRGBA(image.Rect(0, 0, zx.FrameW*3, zx.FrameH*3))
	for y := 0; y < zx.FrameH*3; y++ {
		for x := 0; x < zx.FrameW*3; x++ {
			big.Set(x, y, img.At(x/3, y/3))
		}
	}
	f, err := os.Create(out)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	if err := png.Encode(f, big); err != nil {
		t.Fatal(err)
	}
	t.Logf("Snapshot: %s", out)
}
