package zx

import (
	"math"
	"os/exec"
	"time"
)

// Beeper plays BEEP tones. It shells out to aplay (present on Raspberry
// Pi OS); if aplay is missing it degrades to silent waiting so programs
// still run with correct timing.
type Beeper struct {
	aplay string
	Mute  bool
}

const beepRate = 22050

func NewBeeper() *Beeper {
	p, err := exec.LookPath("aplay")
	if err != nil {
		return &Beeper{}
	}
	return &Beeper{aplay: p}
}

// Beep plays a square wave like the Spectrum's BEEP duration, pitch:
// duration in seconds, pitch in semitones relative to middle C.
func (b *Beeper) Beep(duration, pitch float64) {
	if duration <= 0 {
		return
	}
	if duration > 10 {
		duration = 10
	}
	if b.aplay == "" || b.Mute {
		time.Sleep(time.Duration(duration * float64(time.Second)))
		return
	}
	freq := 261.625565 * math.Pow(2, pitch/12)
	n := int(duration * beepRate)
	samples := make([]byte, n*2)
	period := float64(beepRate) / freq
	for i := 0; i < n; i++ {
		var v int16 = 12000
		if math.Mod(float64(i), period) >= period/2 {
			v = -12000
		}
		samples[i*2] = byte(v)
		samples[i*2+1] = byte(v >> 8)
	}
	cmd := exec.Command(b.aplay, "-q", "-t", "raw", "-f", "S16_LE", "-r", "22050", "-c", "1", "-")
	in, err := cmd.StdinPipe()
	if err != nil {
		time.Sleep(time.Duration(duration * float64(time.Second)))
		return
	}
	if err := cmd.Start(); err != nil {
		time.Sleep(time.Duration(duration * float64(time.Second)))
		return
	}
	in.Write(samples)
	in.Close()
	cmd.Wait()
}
