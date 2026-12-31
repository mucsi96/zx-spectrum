# Fuse (ZX Spectrum) — flash-and-go autostart on Raspberry Pi 3B

Boots a Raspberry Pi 3B straight into the **Fuse** ZX Spectrum emulator, fullscreen,
with **no desktop environment**. Almost everything is provisioned by **cloud-init** on
first boot, so you barely touch the Pi itself.

- **Hardware:** Raspberry Pi 3B
- **OS:** Raspberry Pi OS **Lite**, Debian 13 **Trixie** (image dated 24 Nov 2025 or newer — these ship cloud-init)
- **Imager:** Raspberry Pi **Imager 2.0.6+** (older Imager can't customise Trixie)
- **Emulator:** Fuse **1.9.0**, built from source with **native SDL2**
- **Display path:** SDL2 → KMS/DRM, no X server

---

## Why build from source instead of `apt install`?

The packaged Fuse on Trixie is **1.6.0**, built against the **SDL 1.2** API, which on Trixie
is provided by the **sdl12-compat** shim (SDL 1.2 on top of SDL2). Its OpenGL-scaling path
does **not** work headless under `kmsdrm` — you get a **black screen, no error**.

Fuse has native **SDL 2** since 1.8.0, so it talks to SDL2's `kmsdrm`
backend directly, auto-selects the correct display device, and just works. Hence the source build.

---

# Part A — The cloud-init way (recommended)

Raspberry Pi OS Trixie uses cloud-init for first-boot setup. After flashing, the FAT32 boot
partition (`bootfs`) contains three files: **`user-data`**, **`network-config`**, **`meta-data`**.
We let Imager fill in the tricky identity/Wi-Fi parts, then add a Fuse block to `user-data`.

## Step 1 — Flash with Imager and set the basics

In Raspberry Pi Imager, choose **Raspberry Pi OS Lite (64-bit, Trixie)**, then open the
customisation (gear / "Edit settings") and set:

- **Username + password** (remember the username — you'll reference it below)
- **Wi-Fi** SSID, password, and **Wi-Fi country**
- **Hostname**
- **Enable SSH** (paste a public key if you have one — then you never type a password)
- **Locale / timezone**

Imager writes correct `user-data` + `network-config` from these. Write the image, but **don't
eject yet.**

## Step 2 — Add the Fuse block to `user-data`

Open the `bootfs` partition on your computer and edit **`user-data`**. It already starts with
`#cloud-config` and has a `users:` section from Imager. **Merge** the keys below into it — add
each top-level key once; if a key (e.g. `runcmd:`) already exists, append the items to the
existing list instead of adding a second copy.

```yaml
# ---- add to the existing user-data (do not create a second #cloud-config) ----

package_update: true
packages:
  - build-essential
  - pkg-config
  - libsdl2-dev
  - libpng-dev
  - libxml2-dev
  - zlib1g-dev
  - libgcrypt20-dev
  - libbz2-dev
  - libasound2-dev
  - dialog

write_files:
  # 3-line autostart, staged here and installed into the user's home by the script below.
  # No `exec`, no loop: if Fuse exits you land at a normal shell prompt — never locked out.
  - path: /etc/fuse/bash_profile
    permissions: '0644'
    content: |
      if [ "$(tty)" = "/dev/tty1" ]; then
        spectrum-launcher
      fi

  - path: /usr/local/sbin/setup-fuse.sh
    permissions: '0755'
    content: |
      #!/bin/bash
      set -euxo pipefail

      # ===== CONFIG — the only lines you normally touch ==========================
      FUSE_VER="1.9.0"        # pin a version (1.9.0 or newer) or "auto" for newest
      LIBSPEC_VER="1.6.0"     # libspectrum version to build ("1.6.0", ...) or "auto"
      USER_NAME="pi"          # <<< set to the username you chose in Imager
      # ===========================================================================

      HOME_DIR="$(getent passwd "$USER_NAME" | cut -d: -f6)"
      exec >>/var/log/fuse-build.log 2>&1

      # Resolve "auto" to the newest source tarball on SourceForge (reads the file RSS once).
      sf_latest() {   # $1 = subdir (fuse|libspectrum)   $2 = filename prefix (fuse-|libspectrum-)
        wget -qO- "https://sourceforge.net/projects/fuse-emulator/rss?path=/$1" 2>/dev/null \
          | grep -oE "$2[0-9]+(\.[0-9]+)+\.tar\.gz" \
          | sed -E "s/.*$2//; s/\.tar\.gz//" \
          | sort -V | tail -n1
      }
      [ "$FUSE_VER" = auto ]    && FUSE_VER="$(sf_latest fuse fuse-)"
      [ "$LIBSPEC_VER" = auto ] && LIBSPEC_VER="$(sf_latest libspectrum libspectrum-)"

      mkdir -p /usr/local/src && cd /usr/local/src

      # libspectrum: always built from source
      wget -O "libspectrum-${LIBSPEC_VER}.tar.gz" "https://sourceforge.net/projects/fuse-emulator/files/libspectrum/${LIBSPEC_VER}/libspectrum-${LIBSPEC_VER}.tar.gz/download"
      tar xf "libspectrum-${LIBSPEC_VER}.tar.gz"
      ( cd "libspectrum-${LIBSPEC_VER}" && ./configure --with-fake-glib && make -j"$(nproc)" && make install && ldconfig )

      # Fuse with native SDL2
      wget -O "fuse-${FUSE_VER}.tar.gz" "https://sourceforge.net/projects/fuse-emulator/files/fuse/${FUSE_VER}/fuse-${FUSE_VER}.tar.gz/download"
      tar xf "fuse-${FUSE_VER}.tar.gz"
      ( cd "fuse-${FUSE_VER}" && ./configure --without-gtk --with-sdl && make -j"$(nproc)" && make install && ldconfig )

      # Install the autostart into the user's home, owned by them
      install -m 0644 -o "$USER_NAME" -g "$USER_NAME" /etc/fuse/bash_profile "${HOME_DIR}/.bash_profile"

      # Persistent tape for SAVE/LOAD — created once (empty TZX), never clobbered on re-provision
      if [ ! -f "${HOME_DIR}/tape.tzx" ]; then
        printf 'ZXTape!\x1a\x01\x14' > "${HOME_DIR}/tape.tzx"
        chown "${USER_NAME}:${USER_NAME}" "${HOME_DIR}/tape.tzx"
      fi

      touch /var/local/fuse-setup-done

runcmd:
  - [ raspi-config, nonint, do_boot_behaviour, B2 ]   # console autologin on tty1
  - [ /usr/local/sbin/setup-fuse.sh ]
```

The only value you *must* change is `USER_NAME` in the script — set it to the username you chose
in Imager.

**CONFIG block** (top of `setup-fuse.sh`):

- `FUSE_VER` / `LIBSPEC_VER` — pin exact versions (default `1.9.0` / `1.6.0`), or set either to `auto`
  to build the newest source tarball from SourceForge. There is **no fallback**: if `auto` can't
  resolve a version (or you pin one that doesn't exist), the build fails loudly in the log rather than
  silently using something else. libspectrum is **always built from source** to the chosen version, so
  bumping Fuse to a release needing newer libspectrum just works when you bump both (or set both `auto`).
**Persistent tape (SAVE/LOAD).** First boot creates an empty tape at `~/tape.tzx` (only if absent, so
your saved programs survive re-provisioning). Fuse starts with that tape **inserted but not auto-loaded**:
`--full-screen --no-statusbar --no-auto-load --tape ~/tape.tzx`. Tape traps are on by default, so inside
the Spectrum `LOAD ""` reads from the tape and `SAVE "name"` records to it. Persisting those saves to disk
is a manual step — see *SAVE / LOAD and saving your work* below.

## Step 3 — Boot and wait

Eject, boot the Pi. On **first boot** cloud-init installs the packages and compiles
libspectrum + Fuse. On a Pi 3B this takes roughly **10–15 minutes**. The board is reachable by
SSH the whole time.

Watch progress (optional) over SSH:
```bash
tail -f /var/log/fuse-build.log          # the build
tail -f /var/log/cloud-init-output.log   # everything cloud-init runs
ls /var/local/fuse-setup-done            # appears when the build finished
```

## Step 4 — Reboot once

Autologin was enabled *during* first boot, after the console had already logged in, and the
build finishes after that — so **Fuse won't be running on the very first boot**. Once
`fuse-setup-done` exists:
```bash
sudo reboot
```
It now autologins on tty1 and drops straight into fullscreen Fuse. Every boot after that is
flash-and-go.

---

## Using it

- **F1** — open Fuse's in-app menu (arrow keys + Enter; there's no window manager).
- **File → Exit**, or press **F10**, to quit. Quitting returns you to a shell prompt.
- Over SSH you can stop it with `pkill -f fuse`.

### SAVE / LOAD and saving your work

The persistent tape `~/tape.tzx` is inserted at boot but not auto-run, so you land at BASIC. With tape
traps on (the default):

- `LOAD ""` — load the next program from the tape (your previously saved work).
- `SAVE "name"` — record a program onto the tape.

**Persistence is a manual step.** `SAVE` writes into Fuse's *in-memory* copy of the tape; it is **not**
flushed to disk automatically, and there's no reliable save-on-exit. To keep your work across reboots:
press **F1 → Media → Tape → Write**, then save over `~/tape.tzx` (confirm the overwrite). On the next boot
the tape is re-inserted and `LOAD ""` sees your saved programs.

First-time check: the tape starts empty, so do `SAVE "test"`, then Media → Tape → Write to `~/tape.tzx`,
reboot, and `LOAD ""` — it should come back. Keep "Confirm actions" enabled (default) so a stray reset
doesn't silently discard the in-memory tape.

### Program menu, with the programs in Program Tracker

[`spectrum-launcher`](spectrum-launcher) is the menu shown on the screen. Its texts are German; the command
line stays English. All programs live in [Program Tracker](https://github.com/mucsi96/program-tracker), none on
the SD card. The menu lists them, shows the selected listing in color, and opens it in Fuse, where it doesn't
start by itself.

`SAVE "name"` in Fuse stores the program in Program Tracker while Fuse keeps running: its listing, a tape, and
its screenshot when there is one. Saving a name again adds a version there. Only BASIC programs are stored; the
menu says so after `SAVE "name" SCREEN$` and the like. Pressing **T** (*teilen*) in the menu shares the
selected program, or stops sharing it. Shared programs have a `♦` before their name. They are the favorites in
Program Tracker, and the web app shows only these.

The screenshot is the screen when the program last stopped, or when Fuse was closed while it was still
running. Listing or editing afterwards doesn't change it, and the report, such as `0 OK, 40:1`, isn't in it.
A program gets the screen only if the code that ran is exactly the code saved under its name, no matter
whether it was saved before or after the run. Changed code has no screenshot until it runs. To get a better
one, open the program, let it run, and close Fuse while it shows something good.

**Nachrichten** (*messages*) in the menu shows what you wrote to him under *Messages* in Program Tracker's web app,
newest first. He needs only the arrow keys: Right goes from the list to the text and Left goes back. The one with the
yellow border is active: in the list, Up and Down select a message, and in the text they scroll. Esc goes back to the
menu. Headings are bold and yellow, bold text is white, and code is green with its lines and spaces as you wrote them.
HTML stays text, and a picture is only its description. The console's font lacks `„ “ – …`, so outside of code they
appear as `" " - ...`.

While he hasn't read everything, the menu shows how many are unread, as in **Nachrichten (2)**, in bold green. In the
list, unread ones are bold green with a `•` before the title. A message is read once he goes to its text with Right;
only passing it in the list doesn't count. Program Tracker remembers it, so it stays read after a restart and when you
correct the text. To point out a change, send a new message. The menu looks for new messages when it starts, when Fuse
is closed, when he opens the list, and once a minute. Without a connection he can still read those already loaded. What
he reads then is sent once the connection is back, and is unread again if the Spectrum is switched off before.

**D** (*drucken*) prints the selected message on A4 with its title, once the
[printer is set up](#setting-up-the-printer). Preparing the page takes several seconds. The menu stays usable meanwhile,
and pressing D again doesn't print it twice. When the menu says *Unterwegs zum Drucker*, CUPS has the page and waits if
the printer is off. HTML and pictures are treated as on the screen, so printing loads nothing from outside.

**Technic Hub** connects LEGO Technic hubs (88012), once
[Bluetooth is on](#turning-bluetooth-on-again). While it is open, he presses the green button on a hub, and it is
connected without a code. The menu shows its battery level and what is plugged into ports A to D. At most five hubs are
connected at once; another one is left alone until one of them is gone.

Left and Right choose a port with something plugged in, also on the next hub. Up and Down change its speed by one of six
steps, up to full power in either direction; `↑3/6` is step 3 of 6 in the direction of Up. Against the running direction,
a motor gets slower and stops before it turns the other way. **Space stops everything**, and so does leaving the page.

**X** (*trennen*) disconnects the hub of the chosen port. A hub stays connected when he goes back to the menu or
into Fuse, and the menu shows how many are, as in **Technic Hub (1)**. While the page is closed, no new hub is connected,
so he can use it with the LEGO app. A hub he disconnected is connected again only after it was off for at least
10 seconds, while the page is open.

If the connection is lost, the hub stops its motors by itself: when the Pi lost power, they stood still within
2 seconds. After X they turn for 2 to 3 seconds more, because Bluetooth takes that long to end the connection. Press
Space first to stop them at once.

**The Spectrum needs a connection.** Without one, the menu says so and can't open programs, and tries again every
5 seconds. What he saves then waits in memory and is stored once the connection is back, but **it is lost if the
Spectrum is switched off before**. The menu says what is not saved yet, and asks before switching off. A
program that Program Tracker refuses, such as an empty one, isn't kept; the menu says so.

While Fuse runs, its files are in a folder below `$XDG_RUNTIME_DIR`, which is in memory and which the login on
the console sets. Without that variable, the menu doesn't start Fuse, so nothing ends up on the card by
accident.

Set it up on the Pi, as the kiosk user. Programs are only stored, and screenshots only appear, when Fuse
was built with [`fuse-savehook.patch`](fuse-savehook.patch) (see below).

```bash
sudo apt install git cargo libdbus-1-dev    # cargo brings gcc, which the build needs too
git clone https://github.com/mucsi96/zx-spectrum.git ~/zx-spectrum
cd ~/zx-spectrum/spectrum-launcher
cargo build --release
sudo install target/release/spectrum-launcher /usr/local/bin/
```

Then make `~/.bash_profile` start `spectrum-launcher` (see Step 2) and reboot.

To connect it, create a token in Program Tracker under **Settings > Devices** and put it in `~/.env`,
outside the clone, so it can't be committed to this public repo:

```bash
install -m 600 .env.example ~/.env    # if you already have a ~/.env, add the two lines to it instead
nano ~/.env
```

```bash
PROGRAM_TRACKER_HOST=programs.example.com    # host name only; the connection is always HTTPS
PROGRAM_TRACKER_TOKEN=paste-the-device-token-here
```

Variables already set in the environment win. The menu reads the file for every request, so a change needs no
restart. Without it, the menu can only start an empty Spectrum, and says what is missing.

#### Storing programs from files

`spectrum-launcher save` stores tapes and `.bas` listings in Program Tracker, with the same settings as the menu:

```bash
spectrum-launcher save programs/06-ratespiel.bas ~/old-tapes/*.tzx
```

Each program is named after its file, without the extension, and gets the `NAME.png` next to it as its
screenshot if there is one. Storing a name again adds a version there, or changes nothing if the listing is
still the same. A new program is not shared, so the web app doesn't show it until he presses **T**. The
command says what became of each file. A wrong file doesn't stop the others, but a missing connection or a
wrong token does. After fixing it, run the same command again.

#### Setting up the printer

The menu needs this to print messages. It takes a printer on the same network that
speaks AirPrint, which needs no driver. CUPS sends the pages to it, and WeasyPrint lays them out. Without
`--no-install-recommends`, `apt` also brings scanner drivers and a service that looks for printers all the time.

```bash
sudo apt install --no-install-recommends cups weasyprint
sudo lpinfo --include-schemes dnssd -v    # lists the printers that are switched on
```

Copy the address of yours, which starts with `dnssd://`. It contains the printer's name instead of its IP address, so it
stays right when the router gives the printer a new one. Make it the default printer:

```bash
sudo lpadmin -p printer -E -m everywhere -v 'dnssd://Example%20Printer._ipp._tcp.local/?uuid=...'
sudo lpadmin -d printer
```

Print a test page, and check that it comes out on A4 with its umlauts:

```bash
echo '<meta charset="utf-8"><style>@page { size: A4 }</style><h1>Testseite: ä ö ü ß</h1>' | weasyprint - - | lp
```

`lpstat -t` shows the default printer and what is waiting for it. Look there first when the menu says
*Das Drucken hat nicht geklappt*. CUPS starts only when something is printed, so it
doesn't slow down the boot.

#### Turning Bluetooth on again

The menu needs Bluetooth for LEGO Technic hubs. Earlier versions of `speccy-boot-trim.sh` switched it off, and running
the current one doesn't undo that. To see whether yours is off:

```bash
grep disable-bt /boot/firmware/config.txt    # prints a line if it is off
systemctl is-enabled bluetooth
```

Turn it on again, and restart:

```bash
sudo apt install --no-install-recommends bluez
sudo sed -i.before-bluetooth '/^dtoverlay=disable-bt$/d' /boot/firmware/config.txt
sudo systemctl enable bluetooth
sudo reboot
```

Raspberry Pi OS blocks the radio until it is allowed once. This is remembered, so it is needed only the first time:

```bash
sudo rfkill unblock bluetooth
```

Check it as the kiosk user, without `sudo`. Press the green button on a hub while the search runs:

```bash
bluetoothctl show                      # must say "Powered: yes"
bluetoothctl --timeout 20 scan le
bluetoothctl devices                   # lists the address of the hub
bluetoothctl info 90:84:2B:00:00:00    # use its address, within 30 seconds after the search
```

For a Technic hub, `ManufacturerData.Key` is `0x0397`, and the second byte of `ManufacturerData.Value` is `80`.

#### Fuse with the patch

Build it from a fresh copy of the source, and keep the installed Fuse to be able to go back. The packages and
the libspectrum of Step 2 are enough.

```bash
sudo cp -n /usr/local/bin/fuse /usr/local/bin/fuse.before
mkdir -p ~/fuse-build && cd ~/fuse-build
wget -O fuse-1.9.0.tar.gz "https://sourceforge.net/projects/fuse-emulator/files/fuse/1.9.0/fuse-1.9.0.tar.gz/download"
echo "34618c419e215e16ae4584f227e899e4e55be1ddb90fb03380c910ac16cab38a  fuse-1.9.0.tar.gz" | sha256sum -c
tar xf fuse-1.9.0.tar.gz && cd fuse-1.9.0
patch -p0 < ~/zx-spectrum/fuse-savehook.patch
./configure --without-gtk --with-sdl    # must end with "User interface: sdl2" and "libpng support: yes"
make -j4 && sudo make install
```

To go back: `sudo cp /usr/local/bin/fuse.before /usr/local/bin/fuse`. With a Fuse without the patch, the menu
still opens programs, but nothing he saves is stored.

`--with-sdl` is right for 1.9.0, where it means SDL 2. There, `--with-sdl2` gives only a warning and builds the
X11 interface, which can't start without a desktop. Fuse 1.8.0 is the other way round: it needs `--with-sdl2`.

#### On any computer

To run a listing on any computer with Rust and Fuse:

```bash
cargo run --release --manifest-path spectrum-launcher/Cargo.toml -- run programs/06-ratespiel.bas
```

`spectrum-launcher --help` lists the other commands and settings. In listings, block graphics appear as
Unicode blocks, user-defined graphics as `\a`..`\u`, and colour codes as `\{n}`.

---

# Part B — Manual reference (understanding / troubleshooting)

Everything cloud-init does above, by hand — useful for fixing a running system or building
without cloud-init.

**Console autologin:** `sudo raspi-config` → System Options → Boot / Auto Login → Console Autologin.

**Build dependencies:**
```bash
sudo apt update
sudo apt install build-essential pkg-config libsdl2-dev libpng-dev \
  libxml2-dev zlib1g-dev libgcrypt20-dev libbz2-dev libasound2-dev
```

Pick your versions once, then reuse them below:
```bash
FUSE_VER=1.9.0
LIBSPEC_VER=1.6.0
```

**libspectrum (always built from source):**
```bash
cd ~
wget -O "libspectrum-${LIBSPEC_VER}.tar.gz" "https://sourceforge.net/projects/fuse-emulator/files/libspectrum/${LIBSPEC_VER}/libspectrum-${LIBSPEC_VER}.tar.gz/download"
tar xf "libspectrum-${LIBSPEC_VER}.tar.gz" && cd "libspectrum-${LIBSPEC_VER}"
./configure --with-fake-glib && make -j4 && sudo make install && sudo ldconfig && cd ~
```

**Fuse with SDL2:**
```bash
cd ~
wget -O "fuse-${FUSE_VER}.tar.gz" "https://sourceforge.net/projects/fuse-emulator/files/fuse/${FUSE_VER}/fuse-${FUSE_VER}.tar.gz/download"
tar xf "fuse-${FUSE_VER}.tar.gz" && cd "fuse-${FUSE_VER}"
./configure --without-gtk --with-sdl      # the summary must show "User interface: sdl2" and libpng
make -j4 && sudo make install && sudo ldconfig && cd ~
```

To find the current newest versions by hand, browse
<https://sourceforge.net/projects/fuse-emulator/files/fuse/> and
<https://sourceforge.net/projects/fuse-emulator/files/libspectrum/>.
The binary is **`/usr/local/bin/fuse`** (a source SDL build is named `fuse`, not `fuse-sdl`),
and it bundles its own ROMs.

**Verify it linked SDL2, not the compat layer:**
```bash
ldd /usr/local/bin/fuse | grep -i sdl      # want: libSDL2-2.0.so.0
```

**Autostart** — put exactly this (and nothing more) in `~/.bash_profile`. It hides the status icons
and inserts (without auto-running) the persistent tape for SAVE/LOAD:
```bash
if [ "$(tty)" = "/dev/tty1" ]; then
    if [ -f "$HOME/tape.tzx" ]; then
        fuse --full-screen --no-statusbar --no-auto-load --tape "$HOME/tape.tzx"
    else
        fuse --full-screen --no-statusbar
    fi
fi
```
Create the empty tape once: `printf 'ZXTape!\x1a\x01\x14' > ~/tape.tzx`

---

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `apt` Fuse: black screen under kmsdrm | 1.6.0 is SDL1.2 via sdl12-compat; GL-scaling fails headless | Build 1.9.0 with native SDL2 |
| Fuse launches **3× / loops**, can't exit | `exec` + console autologin: shell is replaced, getty re-logs-in, re-runs Fuse | Use the plain `fuse --full-screen` block — **no `exec`, no `while` loop** |
| Duplicate launches | The block is in `.bash_profile` more than once (or also in `.profile`) | `grep -n fuse ~/.bash_profile ~/.profile ~/.bashrc` — keep one copy in `.bash_profile` |
| Locked at black screen with blinking `_` | Shell alive but display left in graphics mode | SSH in and `pkill -f fuse`; or type `reset` blind; or Ctrl+Alt+F2 to another console |
| `ldd` shows `libSDL-1.2` | `libsdl2-dev` missing at configure time | Install it, rebuild |
| Imager customisation greyed out / not applied | Old Imager on a Trixie image | Use Imager **2.0.6+** |
| Verify the GL/KMS stack itself | — | `sudo apt install kmscube && kmscube` → spinning cube = stack OK |

> **Note on `SDL_KMSDRM_DEVICE_INDEX`:** you only need this with the old SDL1.2/compat build,
> which sometimes grabs the render-only DRM node. The native-SDL2 Fuse selects the
> connected display node itself, so no index variable is required.

---

## Version notes

- Fuse **1.9.0** (mid-2026) works with libspectrum 1.6.0. Fuse 1.8.0 works too, but needs
  `--with-sdl2` instead of `--with-sdl` in every `configure` command here.
- Debian sid already packages `fuse-emulator-sdl 1.8.0`, so a future Raspberry Pi OS may ship a
  native-SDL2 Fuse. After any `apt` install, check with `ldd $(which fuse-sdl) | grep -i sdl`; if
  it shows `libSDL2`, you can skip the source build entirely.
- No-Imager path: cloud-init also reads hand-written `user-data` + `network-config` (+ an empty
  `meta-data`) placed directly on the boot partition. `network-config` is netplan v2, e.g. a
  `wifis:` block with your SSID/password. Imager just spares you the YAML and the password hashing.