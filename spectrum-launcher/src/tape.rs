//! Reads BASIC programs from .tzx/.tap files and writes .tap files.

use anyhow::{Context, Result, bail, ensure};

const TZX_SIGNATURE: &[u8] = b"ZXTape!\x1a";

/// Returns the bytes of the first BASIC program on a tape, without variables.
pub fn read_program(file: &[u8]) -> Result<Vec<u8>> {
    let blocks = if file.starts_with(TZX_SIGNATURE) {
        tzx_blocks(file.get(10..).unwrap_or_default())?
    } else {
        tap_blocks(file)?
    };
    for pair in blocks.windows(2) {
        // Header: flag 0, type 0 (BASIC), name[10], length, start line, program
        // length, checksum. Data: flag 0xff, bytes, checksum.
        let (header, data) = (pair[0], pair[1]);
        if header.len() == 19 && header[..2] == [0, 0] && data.first() == Some(&0xff) {
            let len = u16::from_le_bytes([header[16], header[17]]) as usize;
            let program = data.get(1..1 + len).context("the tape is cut off")?;
            return Ok(program.to_vec());
        }
    }
    bail!("there is no BASIC program on this tape")
}

fn split(bytes: &[u8], at: usize) -> Result<(&[u8], &[u8])> {
    bytes.split_at_checked(at).context("the tape is cut off")
}

fn u16_at(bytes: &[u8], at: usize) -> Result<usize> {
    let b = bytes.get(at..at + 2).context("the tape is cut off")?;
    Ok(u16::from_le_bytes([b[0], b[1]]) as usize)
}

fn tap_blocks(mut rest: &[u8]) -> Result<Vec<&[u8]>> {
    let mut blocks = Vec::new();
    while !rest.is_empty() {
        let (block, after) = split(&rest[2.min(rest.len())..], u16_at(rest, 0)?)?;
        blocks.push(block);
        rest = after;
    }
    Ok(blocks)
}

fn tzx_blocks(mut rest: &[u8]) -> Result<Vec<&[u8]>> {
    let mut blocks = Vec::new();
    while let Some((id, body)) = rest.split_first() {
        // Size of the fields before the data, and of the data itself.
        let (fields, len) = match id {
            0x10 => (4, u16_at(body, 2)?),
            0x20 => (2, 0),                                               // pause
            0x21 | 0x30 => (1, *body.first().context("cut off")? as usize), // names
            0x22 => (0, 0),                                               // group end
            0x32 => (2, u16_at(body, 0)?),                                // archive info
            _ => bail!("unsupported tape block {id:#04x}"),
        };
        let (data, after) = split(split(body, fields)?.1, len)?;
        if *id == 0x10 {
            blocks.push(data);
        }
        rest = after;
    }
    Ok(blocks)
}

/// Builds a .tap file that runs from `start_line` once loaded.
pub fn write_tap(name: &str, program: &[u8], start_line: u16) -> Result<Vec<u8>> {
    ensure!(program.len() <= 41_000, "the program is too big for a 48K Spectrum");
    let len = (program.len() as u16).to_le_bytes();
    let mut header = vec![0];
    let printable = name.bytes().filter(|b| (0x20..0x7f).contains(b));
    header.extend(printable.chain(std::iter::repeat(b' ')).take(10));
    header.extend(len);
    header.extend(start_line.to_le_bytes());
    header.extend(len);

    let mut tap = Vec::new();
    for (flag, body) in [(0x00, &header[..]), (0xff, program)] {
        tap.extend((body.len() as u16 + 2).to_le_bytes());
        tap.push(flag);
        tap.extend(body);
        tap.push(body.iter().fold(flag, |sum, b| sum ^ b));
    }
    Ok(tap)
}

/// Builds a .tap file that runs a saved program from its first line once loaded.
pub fn self_starting(name: &str, program: &[u8]) -> Result<Vec<u8>> {
    let first_line = program.first_chunk().map_or(0, |number| u16::from_be_bytes(*number));
    write_tap(name, program, first_line)
}

/// Builds a .tap file with a saved program that doesn't start by itself.
pub fn waiting(name: &str, program: &[u8]) -> Result<Vec<u8>> {
    // Where a start line would be, the ROM reads any number from 0x4000 on as none.
    write_tap(name, program, 0x8000)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &[u8] = &[0, 10, 2, 0, 0xfb, 0x0d];

    /// The layout Fuse writes: every tape block in a TZX 0x10 block.
    fn as_tzx(tap: &[u8]) -> Vec<u8> {
        let mut tzx = [TZX_SIGNATURE, &[1, 20]].concat();
        for block in tap_blocks(tap).unwrap() {
            tzx.extend([0x10, 0xe8, 0x03]);
            tzx.extend((block.len() as u16).to_le_bytes());
            tzx.extend(block);
        }
        tzx
    }

    #[test]
    fn reads_back_both_formats() {
        let tap = write_tap("ratespiel", PROGRAM, 10).unwrap();
        assert_eq!(tap.len(), 21 + 2 + PROGRAM.len() + 2);
        assert_eq!(read_program(&tap).unwrap(), PROGRAM);
        assert_eq!(read_program(&as_tzx(&tap)).unwrap(), PROGRAM);
    }

    #[test]
    fn starts_a_saved_program_from_its_first_line() {
        assert_eq!(self_starting("x", PROGRAM).unwrap(), write_tap("x", PROGRAM, 10).unwrap());
    }

    #[test]
    fn an_opened_program_does_not_start_by_itself() {
        let tap = waiting("x", PROGRAM).unwrap();
        assert_eq!(read_program(&tap).unwrap(), PROGRAM);
        // The start line in the header, after its length, flag, type, name and size.
        assert_eq!(tap[16..18], [0x00, 0x80]);
    }

    #[test]
    fn damaged_tapes_are_errors() {
        let tzx = as_tzx(&write_tap("x", PROGRAM, 10).unwrap());
        for len in 0..tzx.len() {
            assert!(read_program(&tzx[..len]).is_err());
        }
    }
}
