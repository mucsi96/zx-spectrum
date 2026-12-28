//! Program picker for the Fuse ZX Spectrum kiosk, and tools for its programs.

mod basic;
mod menu;
mod outbox;
mod screenshot;
mod settings;
mod stripes;
mod tape;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};

const USAGE: &str = "\
Usage:
  spectrum-launcher                      show the program menu
  spectrum-launcher run FILE             run a .bas listing (or a tape) in Fuse
  spectrum-launcher list TAPE            print the listing of a .tzx/.tap file
  spectrum-launcher tap FILE.bas OUT.tap convert a listing for any emulator

Environment:
  SPECTRUM_TAPES  saved programs    (default: ~/tapes)
  FUSE            emulator to start (default: fuse)

Where the menu sends programs, from the environment or else from ~/.env:
  PROGRAM_TRACKER_HOST   host name of Program Tracker, such as programs.example.com
  PROGRAM_TRACKER_TOKEN  device token from Program Tracker's Settings > Devices";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] => menu::run(tapes_folder()?),
        ["run", file] => run(Path::new(file)),
        ["list", file] => {
            print!("{}", listing(Path::new(file))?);
            Ok(())
        }
        ["tap", from, to] => {
            std::fs::write(to, bas_to_tap(Path::new(from))?)
                .with_context(|| format!("cannot write {to}"))
        }
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

fn tapes_folder() -> Result<PathBuf> {
    match std::env::var_os("SPECTRUM_TAPES") {
        Some(path) => Ok(path.into()),
        None => {
            let home = std::env::var_os("HOME").context("HOME is not set")?;
            Ok(Path::new(&home).join("tapes"))
        }
    }
}

fn fuse() -> Command {
    Command::new(std::env::var_os("FUSE").unwrap_or("fuse".into()))
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))
}

/// The tapes in a folder, by name.
fn tapes(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            // Fuse's half-written files are named .NAME.tzx.tmp
            path.extension().is_some_and(|e| e == "tzx" || e == "tap")
        })
        .collect();
    paths.sort();
    Ok(paths)
}

/// The name of a tape or listing: its file name without the extension.
fn program_name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// The text listing of the program on a tape.
fn listing(tape: &Path) -> Result<String> {
    basic::to_text(&tape::read_program(&read(tape)?)?)
}

fn bas_to_tap(path: &Path) -> Result<Vec<u8>> {
    let text = String::from_utf8(read(path)?).context("the listing is not UTF-8 text")?;
    let program = basic::from_text(&text).with_context(|| path.display().to_string())?;
    tape::write_tap(&program_name(path), &program.bytes, program.first_line)
}

fn run(path: &Path) -> Result<()> {
    let is_listing = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bas"));
    let mut temporary = None;
    let tape = if is_listing {
        let file = std::env::temp_dir().join(format!("spectrum-{}.tap", std::process::id()));
        std::fs::write(&file, bas_to_tap(path)?)?;
        temporary.insert(file).as_path()
    } else {
        path
    };
    let status = fuse().arg("--tape").arg(tape).status();
    if let Some(file) = &temporary {
        let _ = std::fs::remove_file(file);
    }
    let status = status.context("cannot start Fuse (is it installed? otherwise set FUSE)")?;
    ensure!(status.success(), "Fuse stopped with {status}");
    Ok(())
}
