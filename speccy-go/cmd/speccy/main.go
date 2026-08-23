// speccy is the Speccy-Go BASIC environment: a ZX-Spectrum-style BASIC
// for kids, in German, that transpiles to Go under the hood.
//
//	speccy          start the environment (fullscreen framebuffer)
//	speccy doctor   check display, keyboard, sound and Go toolchain
//	speccy version  print the version
package main

import (
	"fmt"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"syscall"
	"time"

	speccygo "github.com/mucsi96/zx-spectrum/speccy-go"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/basic"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/gogen"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/shell"
	"github.com/mucsi96/zx-spectrum/speccy-go/pkg/zx"
)

func main() {
	if len(os.Args) > 1 {
		switch os.Args[1] {
		case "doctor":
			os.Exit(doctor())
		case "version", "--version", "-v":
			fmt.Println("Speccy-Go BASIC", speccygo.Version)
			return
		case "prime":
			os.Exit(prime())
		default:
			fmt.Fprintf(os.Stderr, "Unbekannter Befehl: %s (probier: speccy, speccy doctor)\n", os.Args[1])
			os.Exit(2)
		}
	}
	os.Exit(run())
}

func storeDir() string {
	if d := os.Getenv("SPECCY_HOME"); d != "" {
		return d
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return "Speccy"
	}
	return filepath.Join(home, "Speccy")
}

func cacheDir() string {
	base, err := os.UserCacheDir()
	if err != nil {
		base = os.TempDir()
	}
	return filepath.Join(base, "speccy-go")
}

func run() int {
	displayKind := os.Getenv("SPECCY_DISPLAY")
	if displayKind == "" {
		displayKind = "fb"
	}
	disp, err := zx.OpenDisplay(displayKind)
	if err != nil {
		fmt.Fprintln(os.Stderr, "Kein Bild:", err)
		fmt.Fprintln(os.Stderr, "Tipp: 'speccy doctor' zeigt, was fehlt.")
		return 1
	}
	defer disp.Close()

	var input zx.Source
	if os.Getenv("SPECCY_NOINPUT") == "1" {
		input = zx.NewScriptSource(16)
	} else {
		src, err := zx.OpenEvdev()
		if err != nil {
			disp.Close()
			fmt.Fprintln(os.Stderr, "Keine Tastatur:", err)
			fmt.Fprintln(os.Stderr, "Tipp: 'speccy doctor' zeigt, was fehlt.")
			return 1
		}
		input = src
	}
	defer input.Close()

	beeper := zx.NewBeeper()
	if os.Getenv("SPECCY_MUTE") == "1" {
		beeper.Mute = true
	}

	sh, err := shell.New(shell.Config{
		StoreDir: storeDir(),
		CacheDir: cacheDir(),
		Display:  disp,
		Input:    input,
		Beeper:   beeper,
		ReopenInput: func() zx.Source {
			if os.Getenv("SPECCY_NOINPUT") == "1" {
				return zx.NewScriptSource(16)
			}
			src, err := zx.OpenEvdev()
			if err != nil {
				return zx.NewScriptSource(16)
			}
			return src
		},
		ChildEnv: []string{"SPECCY_DISPLAY=" + displayKind},
	})
	if err != nil {
		fmt.Fprintln(os.Stderr, "Start fehlgeschlagen:", err)
		return 1
	}

	// Restore the console even on SIGTERM (systemd stop, etc).
	sig := make(chan os.Signal, 1)
	signal.Notify(sig, syscall.SIGINT, syscall.SIGTERM)
	go func() {
		<-sig
		input.Close()
		disp.Close()
		os.Exit(0)
	}()

	sh.Run()
	return 0
}

// prime compiles a tiny program once so the Go build cache is warm and
// the first RUN is fast.
func prime() int {
	fmt.Println("Waerme den Go-Uebersetzer vor (das erste Mal dauert etwas)...")
	stmts, err := basic.ParseStmts(`PRINT "bereit"`, false)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	src, err := gogen.Generate([]*basic.Line{{Num: 10, Stmts: stmts, Src: `PRINT "bereit"`}}, gogen.Options{})
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	b := shell.NewBuilder(filepath.Join(cacheDir(), "run"))
	start := time.Now()
	if _, err := b.Build(src); err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	fmt.Printf("Fertig in %.1fs — RUN ist jetzt schnell.\n", time.Since(start).Seconds())
	return 0
}

func doctor() int {
	fmt.Println("Speccy-Go doctor — prueft die Umgebung")
	fmt.Println()
	rc := 0
	check := func(name string, err error, hint string) {
		if err == nil {
			fmt.Printf("  OK      %s\n", name)
			return
		}
		rc = 1
		fmt.Printf("  FEHLER  %s: %v\n", name, err)
		if hint != "" {
			fmt.Printf("          Tipp: %s\n", hint)
		}
	}

	// Go toolchain (needed at runtime: RUN compiles the program).
	goBin, err := exec.LookPath("go")
	check("Go-Werkzeuge", err, "Go installieren, siehe README (RUN braucht den Go-Compiler)")
	if err == nil {
		out, _ := exec.Command(goBin, "version").Output()
		fmt.Printf("          %s", out)
	}

	// Framebuffer.
	fb, err := zx.OpenFramebuffer("/dev/fb0")
	hint := "auf der Konsole starten (nicht unter X); Benutzer in die Gruppe 'video': sudo usermod -a -G video $USER"
	check("Bildschirm /dev/fb0", err, hint)
	if err == nil {
		fmt.Printf("          %s\n", fb.Info())
		fb.Close()
	}

	// Keyboard.
	kb, err := zx.OpenEvdev()
	check("Tastatur (evdev)", err, "Benutzer in die Gruppe 'input': sudo usermod -a -G input $USER; danach neu anmelden")
	if err == nil {
		for _, n := range kb.DeviceNames() {
			fmt.Printf("          %s\n", n)
		}
		kb.Close()
	}

	// Sound.
	_, err = exec.LookPath("aplay")
	check("Ton (aplay)", err, "sudo apt install alsa-utils — ohne bleibt BEEP stumm")

	// Program folder.
	dir := storeDir()
	err = os.MkdirAll(filepath.Join(dir, "Programme"), 0o755)
	check("Programmordner "+dir, err, "")

	fmt.Println()
	if rc == 0 {
		fmt.Println("Alles gut — einfach 'speccy' starten!")
	} else {
		fmt.Println("Bitte die FEHLER oben beheben und nochmal pruefen.")
	}
	return rc
}
