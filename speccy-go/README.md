# Speccy-Go BASIC — ein ZX Spectrum für Kinder, in Go

A ZX-Spectrum-style BASIC environment for a Raspberry Pi 3B that **looks and
feels like the rubber-key 48K** — same screen, same colours, same block
graphics, same one-keypress keyword entry (so the Speccy stickers on the
keyboard are the real keymap) — but **under the hood every RUN transpiles the
BASIC program to Go, compiles it and runs the binary**.

All messages, error reports and example programs are **in German**, for a
seven-year-old who reads German but no English yet.

![Screenshot](docs/screenshot.png)

## What you get

- **The 48K editor experience**: line numbers, the flashing `K`/`L`/`C`/`E`/`G`
  cursor, one press of <kbd>P</kbd> types `PRINT`, `SS`+<kbd>G</kbd> types
  `THEN`, graphics mode types block characters. Syntax errors show the
  classic flashing `?` at the exact spot — plus (an improvement over the
  original) a German hint in the bottom line.
- **Auto-listing with syntax highlighting**: keywords blue, strings red,
  numbers magenta, `REM` comments green, `>` marks the current line.
- **RUN = transpile → `go build` → execute.** While Go compiles, the border
  shows tape-loading stripes. The compiled program takes over the screen and
  keyboard, and hands both back with a Spectrum-style report, in German:
  `0 OK, 20:1`, `L BREAK im Programm, 30:2`, `C Unsinn im BASIC` …
- **Graphics and sound**: `PLOT`, `DRAW` (including arcs: `DRAW 40,0,PI`),
  `CIRCLE`, `INK`/`PAPER`/`BRIGHT`/`FLASH`/`INVERSE`/`OVER`, `BORDER`,
  attribute clash included; `BEEP` plays square waves through ALSA.
- **SAVE / LOAD / CAT / ERASE** work on plain-text `.bas` files in
  `~/Speccy/Programme/` — readable and editable from any computer. The
  current program is **autosaved on every change**, so pulling the plug
  (it is a Spectrum, after all) loses nothing. `ERASE` moves files to
  `~/Speccy/Papierkorb` instead of deleting them.
- **Variables survive direct commands** (`LET a=5` … `PRINT a` works, `RUN`
  clears them) — like the original.
- No X server, no SDL, no C libraries: pure Go writing straight to
  `/dev/fb0`, keyboard straight from evdev. That keeps `go build` of a
  child program at a few seconds on a Pi 3B.
- **Terminal mode**: without a framebuffer (WSL2, SSH into the Pi, any
  Linux terminal) the whole environment — editor, colours, block
  graphics, RUN — renders as ANSI in the terminal instead. `speccy`
  picks the right mode automatically.

## How it works

```
Keyboard (evdev, by physical position — stickers included)
        │
   Speccy shell  ─ editor, listing, direct commands ─→ /dev/fb0 (fullscreen)
        │ RUN
        ▼
   BASIC parser ─→ Go source ─→ `go build` (offline, cached) ─→ child process
                                                                │ screen + vars
                                                                ▼
                                    report ("0 OK, 20:1") back to the shell
```

The generated program links a small runtime (`pkg/zxrt` + `pkg/zx`) that is
embedded in the `speccy` binary and materialised as a dependency-free Go
module in `~/.cache/speccy-go/run/` — so `RUN` needs no network, ever.
Direct commands with constant arguments (`BORDER 2`, `PRINT 2+3`,
`PLOT 100,80`) execute instantly in the shell; anything with variables or
loops goes through the compiler like a real program.

## Install on a Raspberry Pi 3B (Raspberry Pi OS Lite)

Same philosophy as the Fuse setup in this repo: boots to the console, no
desktop. Two routes:

**A — on the Pi:**

```sh
sudo apt install -y git
git clone https://github.com/mucsi96/zx-spectrum.git
cd zx-spectrum/speccy-go
./install/install.sh --autostart   # omit --autostart to start it manually
sudo raspi-config nonint do_boot_behaviour B2   # console autologin on tty1
sudo reboot
```

The script installs Go (also needed at runtime — `RUN` compiles!), builds
`speccy` into `/usr/local/bin`, puts the user into the `video` and `input`
groups, copies the example programs and warms the Go build cache so the
first `RUN` is quick.

**B — flash-and-go with cloud-init:** merge
[`install/user-data-speccy.yaml`](install/user-data-speccy.yaml) into the
Imager-generated `user-data`, set `USER_NAME`, boot. Details of the
procedure are in the [repo README](../README.md).

**Check the setup any time:**

```sh
speccy doctor    # checks framebuffer, keyboard, Go, sound — with hints
```

On the Pi's own console `speccy` runs fullscreen on the framebuffer;
<kbd>F10</kbd> quits to the shell, exactly like the Fuse launcher. Tip
against the screen going dark mid-game: add `consoleblank=0` to
`/boot/firmware/cmdline.txt`.

## Trying it on WSL2 (or over SSH) — terminal mode

The exact same program runs inside any Linux terminal — WSL2 on Windows,
an SSH session into the Pi, a desktop terminal:

```sh
cd zx-spectrum/speccy-go
go test ./...        # full suite, including compiled BASIC end-to-end
go run ./cmd/speccy  # starts in terminal mode automatically
```

(With Nix: `nix develop` provides Go and aplay, matching the other dev
shells in this repo.)

Without `/dev/fb0` the display auto-selects **term mode**: the ZX screen
becomes 34×26 truecolor terminal cells (text as real characters,
PLOT/DRAW graphics as block characters), and the keyboard is read from
raw stdin. RUN works exactly as on the Pi — transpile, `go build`,
border stripes, child program, German report — the child just draws into
the same terminal. Set `SPECCY_DISPLAY=term` or `=fb` to force a mode.

Because terminals deliver characters instead of key positions, a few
chords get substitutes in term mode:

| On the Pi (fb) | In a terminal |
|---|---|
| `CS`+`SS` (E mode) | <kbd>Tab</kbd> |
| `CS`+9 (graphics mode) | <kbd>Ctrl</kbd>+<kbd>G</kbd> |
| BREAK (`CS`+Space) | <kbd>Esc</kbd> or <kbd>Ctrl</kbd>+<kbd>C</kbd> |
| F10 (quit) | <kbd>F10</kbd> or <kbd>Ctrl</kbd>+<kbd>Q</kbd> |
| — | <kbd>Ctrl</kbd>+<kbd>L</kbd> repaints the screen |

Everything else is just typed: letters give keywords in K mode as usual
(`p` at the start of a line still types `PRINT`), symbols like `"` `+`
`<` work directly, arrows/Backspace map to the ZX chords. `INKEY$` games
work with tapped keys (a terminal cannot report keys being held). BEEP
is silent where there is no ALSA (WSL2), with correct timing.

## The keyboard (put your rubber-key stickers on!)

Keys are read by **physical position**, so the host keyboard layout is
irrelevant — the stickers *are* the layout. `CS` = Caps Shift =
<kbd>Shift</kbd>; `SS` = Symbol Shift = <kbd>Ctrl</kbd>, <kbd>Alt</kbd>, or
the <kbd>,</kbd> key (which sits where the real SS key is).

Cursor mode rules like the 48K: at the start of a statement the cursor is
`K` and one key press produces a whole keyword; afterwards it is `L`
(letters). `CS`+`SS` switches to `E` (extended) for the green/red words;
`CS`+<kbd>9</kbd> toggles `G` (graphics).

| Key | K mode | SS (red) | E mode (green) | E+SS (red) |
|----|--------|----------|----------------|-------------|
| Q | PLOT | `<=` | SIN | ASN |
| W | DRAW | `<>` | COS | ACS |
| E | REM | `>=` | TAN | ATN |
| R | RUN | `<` | INT | VERIFY |
| T | RANDOMIZE | `>` | RND | MERGE |
| Y | RETURN | AND | STR$ | `[` |
| U | IF | OR | CHR$ | `]` |
| I | INPUT | AT | CODE | IN |
| O | POKE | `;` | PEEK | OUT |
| P | PRINT | `"` | TAB | `©` |
| A | NEW | STOP | READ | `~` |
| S | SAVE | NOT | RESTORE | `\|` |
| D | DIM | STEP | DATA | `\` |
| F | FOR | TO | SGN | `{` |
| G | GO TO | THEN | ABS | `}` |
| H | GO SUB | `↑` | SQR | CIRCLE |
| J | LOAD | `-` | VAL | VAL$ |
| K | LIST | `+` | LEN | SCREEN$ |
| L | LET | `=` | USR | ATTR |
| Z | COPY | `:` | LN | BEEP |
| X | CLEAR | `£` | EXP | INK |
| C | CONT | `?` | LPRINT | PAPER |
| V | CLS | `/` | LLIST | FLASH |
| B | BORDER | `*` | BIN | BRIGHT |
| N | NEXT | `,` | INKEY$ | OVER |
| M | PAUSE | `.` | PI | INVERSE |

Digits: `SS`+digit gives `! @ # $ % & ' ( ) _`; `CS`+digit gives the editor
controls — 1 EDIT, 2 CAPS LOCK, 5–8 cursor keys, 9 GRAPHICS, 0 DELETE.
`E`+`SS`+9 is CAT, `E`+`SS`+7 is ERASE.

Modern conveniences that map to the same chords: the **arrow keys**,
<kbd>Backspace</kbd>/<kbd>Delete</kbd> (= `CS`+0), <kbd>CapsLock</kbd>
(= `CS`+2), and <kbd>Esc</kbd> = **BREAK** (= `CS`+Space — stops a running
program, clears the input line in the editor). <kbd>F10</kbd> quits.

## Spickzettel (für den Nachwuchs, zum Ausdrucken)

**So schreibst du ein Programm:** Zahl tippen, Befehl drücken, `ENTER`.

```
10 PRINT "hallo"        (Taste P schreibt PRINT von selbst!)
20 GO TO 10             (Taste G schreibt GO TO)
RUN                     (Taste R und dann ENTER — los geht's!)
```

| Du willst … | Taste(n) |
|---|---|
| Etwas hinschreiben | `P` → `PRINT` |
| Eine Frage stellen | `I` → `INPUT` |
| Etwas merken | `L` → `LET`, z.B. `LET punkte=0` |
| Zu einer Zeile springen | `G` → `GO TO` |
| Wenn-dann | `U` → `IF`, dann `SS`+`G` → `THEN` |
| Zählen | `F` → `FOR` … `SS`+`F` → `TO` … `N` → `NEXT` |
| Malen | `Q` → `PLOT`, `W` → `DRAW`, `E`-Modus+`SS`+`H` → `CIRCLE` |
| Farben | `B` → `BORDER`, im `E`-Modus mit `SS`: `INK`, `PAPER` |
| Musik | im `E`-Modus mit `SS`: `Z` → `BEEP`, z.B. `BEEP .5,7` |
| Programm starten | `R` → `RUN`, dann `ENTER` |
| Programm anhalten | `Esc` (BREAK) |
| Speichern | `S` → `SAVE "name"` |
| Laden | `J` → `LOAD "name"` |
| Was ist gespeichert? | `E`-Modus (`Shift`+`Strg`), dann `SS`+`9` → `CAT` |
| Zeile ändern | Pfeil hoch/runter zur Zeile, dann `Shift`+`1` (EDIT) |

**Wenn ein `?` blinkt:** Da stimmt etwas nicht — die unterste Zeile sagt dir
auf Deutsch, was fehlt. **Meldungen nach RUN:** `0 OK` heißt alles gut;
`L BREAK im Programm` heißt: du hast Esc gedrückt; bei allem anderen steht
hinten die Zeilennummer, wo es passiert ist — z.B. `C Unsinn im BASIC, 20:1`.

Beispiele zum Laden: `LOAD "malen"`, `LOAD "zahlenraten"`,
`LOAD "sterne-fangen"`, `LOAD "melodie"`, `LOAD "regenbogen"`.

## Supported BASIC

Statements: `PRINT` (with `AT`, `TAB`, `;` `,` `'` and colour items),
`INPUT` (with prompts), `LET` (optional), `IF … THEN`, `FOR/NEXT/STEP`,
`GO TO`, `GO SUB/RETURN`, `REM`, `STOP`, `CLS`, `CLEAR`, `BORDER`,
`INK PAPER BRIGHT FLASH INVERSE OVER` (as statements and as `PRINT`/`PLOT`
items), `PLOT`, `DRAW` (with arc angle), `CIRCLE`, `PAUSE`, `BEEP`,
`RANDOMIZE`, `DIM`, `READ/DATA/RESTORE`, and as direct commands
`RUN`, `LIST`/`LLIST`, `NEW`, `SAVE`, `LOAD`, `CAT`, `ERASE`.

Functions: `SIN COS TAN ASN ACS ATN LN EXP INT SQR SGN ABS RND PI`,
`LEN CODE VAL STR$ CHR$ INKEY$ BIN`, `SCREEN$(z,s)`, `ATTR(z,s)`,
`POINT(x,y)`. String slicing works: `a$(2 TO 5)`, `a$(3)`, including
assignment into a slice. Operator quirks are faithful: functions bind
tighter than operators (`INT 2.7*10` = 20), `NOT` binds looser than
comparisons, `a AND b` returns `a` or 0.

### Honest differences to a real 48K

- **Errors** happen at friendlier places: syntax errors are refused at
  ENTER (flashing `?` + German hint) instead of at RUN, and reports are in
  German. Codes and the `code message, line:statement` shape match the
  original.
- `POKE`, `PEEK`, `USR`, `IN`, `OUT`, `CONT`, `DEF FN` don't exist — the
  editor tells you so in German instead of accepting them.
- `VAL` parses plain numbers only (the original evaluated expressions).
- No tape timing: `SAVE`/`LOAD` are instant files. `SAVE … LINE` (autostart)
  is not supported.
- `RANDOMIZE n` as a *direct* command doesn't carry the seed into the next
  `RUN` (inside a program it works).
- UDGs (`CS`+9 mode letters) print as the letters A–U; there is no `POKE
  USR "a"` to redefine them yet.
- Timing differs: compiled Go is *much* faster than a Z80. `PAUSE` frames
  are still 1/50s.

## For the grown-up: development

```sh
cd speccy-go
go test ./...      # includes end-to-end: BASIC → Go → build → run headless
go vet ./...
```

Everything runs headless too (`SPECCY_DISPLAY=headless`,
`SPECCY_NOINPUT=1`), which is how the tests drive the full pipeline,
including the shell editor with simulated rubber-key presses, the
framebuffer pixel packing against a fake framebuffer, the evdev parser
against synthetic events, and a complete terminal-mode session (raw
bytes in, ANSI out, compiled RUN through the stdin-forwarding pipe).
The kernel constants and struct offsets used by the framebuffer, evdev
and termios code are verified against the Linux headers.

Useful environment variables: `SPECCY_DISPLAY` (`fb`/`term`/`headless`,
default auto), `SPECCY_HOME` (program folder, default `~/Speccy`),
`SPECCY_FB` (framebuffer device), `SPECCY_SCALE` (integer zoom),
`SPECCY_KEYBOARD` (force an input device), `SPECCY_MUTE=1`.

Package map: `pkg/zx` screen/font/keyboard/framebuffer · `pkg/basic`
lexer/parser/const-eval · `pkg/gogen` transpiler · `pkg/zxrt` runtime for
generated programs · `pkg/shell` editor+direct mode+RUN pipeline ·
`cmd/speccy` binary (`doctor`, `prime`, `version`).
