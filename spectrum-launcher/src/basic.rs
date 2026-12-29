//! Converts Sinclair BASIC between the bytes stored on tape and a text listing.
//!
//! Characters that plain text lacks are written as: block graphics -> Unicode
//! blocks, user-defined graphics -> `\a`..`\u`, backslash -> `\\`, and anything
//! else (colour codes etc.) -> `\{n}` with the decimal byte value.

use std::fmt::Display;

use anyhow::{Context, Result, bail, ensure};

const FIRST_TOKEN: u8 = 0xa5;
/// Tokens from here on are listed with a space in front of them.
const FIRST_SPACED_TOKEN: u8 = 0xc5;
const BIN: u8 = 0xc4;
const DEF_FN: u8 = 0xce;
const REM: u8 = 0xea;
/// Precedes the 5-byte binary value the ROM hides after each number.
const NUMBER: u8 = 0x0e;
const NEWLINE: u8 = 0x0d;

#[rustfmt::skip]
const TOKENS: [&str; 91] = [
    "RND", "INKEY$", "PI", "FN", "POINT", "SCREEN$", "ATTR", "AT", "TAB", "VAL$",
    "CODE", "VAL", "LEN", "SIN", "COS", "TAN", "ASN", "ACS", "ATN", "LN", "EXP",
    "INT", "SQR", "SGN", "ABS", "PEEK", "IN", "USR", "STR$", "CHR$", "NOT", "BIN",
    "OR", "AND", "<=", ">=", "<>", "LINE", "THEN", "TO", "STEP", "DEF FN", "CAT",
    "FORMAT", "MOVE", "ERASE", "OPEN #", "CLOSE #", "MERGE", "VERIFY", "BEEP",
    "CIRCLE", "INK", "PAPER", "FLASH", "BRIGHT", "INVERSE", "OVER", "OUT",
    "LPRINT", "LLIST", "STOP", "READ", "DATA", "RESTORE", "NEW", "BORDER",
    "CONTINUE", "DIM", "REM", "FOR", "GO TO", "GO SUB", "INPUT", "LOAD", "LIST",
    "LET", "PAUSE", "NEXT", "POKE", "PRINT", "PLOT", "RUN", "SAVE", "RANDOMIZE",
    "IF", "CLS", "DRAW", "CLEAR", "RETURN", "COPY",
];

/// Spellings people type by habit.
const ALIASES: [(&str, &str); 2] = [("GOTO", "GO TO"), ("GOSUB", "GO SUB")];

/// Block graphics 0x81..=0x8f. (0x80 looks like a space, so it is escaped.)
const BLOCKS: [char; 15] = [
    '▝', '▘', '▀', '▗', '▐', '▚', '▜', '▖', '▞', '▌', '▛', '▄', '▟', '▙', '█',
];

/// What a piece of a listing is, so that it can be coloured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    LineNumber,
    Keyword,
    String,
    Number,
    Comment,
    Plain,
}

pub type Piece = (Kind, String);

/// Turns the program area of a tape file into a text listing.
pub fn to_text(program: &[u8]) -> Result<String> {
    let mut text = String::new();
    for line in to_lines(program)? {
        text.extend(line.into_iter().map(|(_, piece)| piece));
        text.push('\n');
    }
    Ok(text)
}

/// The lines of the listing in pieces, which joined together are its text.
pub fn to_lines(mut program: &[u8]) -> Result<Vec<Vec<Piece>>> {
    let mut lines = Vec::new();
    while !program.is_empty() {
        ensure!(program.len() >= 4, "the program is cut off");
        let number = u16::from_be_bytes([program[0], program[1]]);
        let len = u16::from_le_bytes([program[2], program[3]]) as usize;
        let body = program
            .get(4..4 + len)
            .with_context(|| format!("line {number} is cut off"))?;
        lines.push(line_to_pieces(number, body));
        program = &program[4 + len..];
    }
    Ok(lines)
}

fn line_to_pieces(number: u16, body: &[u8]) -> Vec<Piece> {
    let mut line = vec![(Kind::LineNumber, number.to_string()), (Kind::Plain, " ".into())];
    let body = body.strip_suffix(&[NEWLINE]).unwrap_or(body);
    let (mut in_string, mut in_rem) = (false, false);
    // The spaces around a keyword are not part of it.
    let space = |in_rem| if in_rem { Kind::Comment } else { Kind::Plain };
    let mut i = 0;
    while i < body.len() {
        let byte = body[i];
        i += 1;
        let kind = match byte {
            _ if in_rem => Kind::Comment,
            _ if in_string => Kind::String,
            b'"' => Kind::String,
            FIRST_TOKEN.. => Kind::Keyword,
            _ => Kind::Plain,
        };
        match byte {
            NUMBER if !in_string && !in_rem => {
                split_off_number(&mut line);
                i += 5;
            }
            FIRST_TOKEN.. if !in_string => {
                let word = TOKENS[(byte - FIRST_TOKEN) as usize];
                let is_word = word.starts_with(|c: char| c.is_ascii_alphabetic());
                if byte >= FIRST_SPACED_TOKEN && is_word && !ends_with_space(&line) {
                    push(&mut line, space(in_rem), ' ');
                }
                push(&mut line, kind, word);
                in_rem |= byte == REM;
                // RND, INKEY$ and PI take no argument, so get no space.
                if byte >= FIRST_TOKEN + 3 && is_word && !word.ends_with('#') {
                    push(&mut line, space(in_rem), ' ');
                }
            }
            // Colour and position codes are followed by one or two parameters.
            0x10..=0x17 => {
                let params = if byte >= 0x16 { 2 } else { 1 };
                let end = (i + params).min(body.len());
                for b in &body[i - 1..end] {
                    push(&mut line, kind, format!("\\{{{b}}}"));
                }
                i = end;
            }
            b'\\' => push(&mut line, kind, "\\\\"),
            0x60 => push(&mut line, kind, '£'),
            0x7f => push(&mut line, kind, '©'),
            0x20..=0x7e => {
                in_string ^= byte == b'"' && !in_rem;
                push(&mut line, kind, byte as char);
            }
            0x81..=0x8f => push(&mut line, kind, BLOCKS[(byte - 0x81) as usize]),
            0x90..=0xa4 => push(&mut line, kind, format!("\\{}", (byte - 0x90 + b'a') as char)),
            _ => push(&mut line, kind, format!("\\{{{byte}}}")),
        }
    }
    // A keyword at the end, such as STOP, leaves its space behind.
    if ends_with_space(&line) && body.last().is_some_and(|b| *b >= FIRST_TOKEN) {
        let (kind, mut text) = line.pop().expect("the line ends with a space");
        text.pop();
        if !text.is_empty() {
            line.push((kind, text));
        }
    }
    line
}

/// Adds text to the last piece, or as a new piece if that has another kind.
fn push(line: &mut Vec<Piece>, kind: Kind, text: impl Display) {
    match line.last_mut() {
        Some((last, piece)) if *last == kind => piece.push_str(&text.to_string()),
        _ => line.push((kind, text.to_string())),
    }
}

fn ends_with_space(line: &[Piece]) -> bool {
    line.last().is_some_and(|(_, text)| text.ends_with(' '))
}

/// Makes the number just written its own piece. Without one, as after an
/// argument of DEF FN, nothing changes.
fn split_off_number(line: &mut Vec<Piece>) {
    let Some((Kind::Plain, text)) = line.last_mut() else { return };
    let is_number = |t: &str| parse_number(t, false).is_ok_and(|(_, len)| len == t.len());
    let Some((start, _)) = text.char_indices().find(|(i, _)| is_number(&text[*i..])) else {
        return;
    };
    let number = text.split_off(start);
    if text.is_empty() {
        line.pop();
    }
    line.push((Kind::Number, number));
}

/// A program as stored on tape, plus the line it should start from.
pub struct Program {
    pub bytes: Vec<u8>,
    pub first_line: u16,
}

/// Turns a text listing into the bytes the Spectrum expects.
pub fn from_text(text: &str) -> Result<Program> {
    let mut lines = std::collections::BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        // Trailing spaces can matter inside REM, so only the front is trimmed.
        let line = line.trim_start();
        if line.trim_end().is_empty() {
            continue;
        }
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        let number: u16 = line[..digits]
            .parse()
            .ok()
            .filter(|n| (1..=9999).contains(n))
            .with_context(|| format!("needs a line number from 1 to 9999: {line}"))?;
        let rest = &line[digits..];
        let body = line_from_text(rest.strip_prefix(' ').unwrap_or(rest))
            .with_context(|| format!("in line {number}"))?;
        lines.insert(number, body); // as on the Spectrum, a repeat replaces
    }
    let first_line = *lines.keys().next().context("the listing is empty")?;
    let mut bytes = Vec::new();
    for (number, body) in lines {
        bytes.extend(number.to_be_bytes());
        bytes.extend(u16::try_from(body.len())?.to_le_bytes());
        bytes.extend(body);
    }
    Ok(Program { bytes, first_line })
}

fn line_from_text(text: &str) -> Result<Vec<u8>> {
    match match_token(text) {
        Some((token, _)) if token >= DEF_FN => {}
        _ => bail!("expected a command in capital letters, such as PRINT, but got: {text}"),
    }

    let mut out: Vec<u8> = Vec::new();
    let mut rest = text;
    let mut in_string = false;
    let mut in_name = false; // inside a variable name, where digits are no number
    let mut last_token = 0;
    let mut def_fn_args = false;

    while let Some(c) = rest.chars().next() {
        if in_string || last_token == REM {
            in_string ^= c == '"' && last_token != REM;
            rest = push_char(rest, &mut out)?;
            continue;
        }

        if !(in_name && c.is_ascii_alphanumeric()) {
            if let Some((token, len)) = match_token(rest) {
                // Drop the spaces that a listing adds around keywords.
                let single_space =
                    out.ends_with(b" ") && !out.ends_with(b"  ") && token >= FIRST_SPACED_TOKEN;
                if single_space {
                    out.pop();
                }
                out.push(token);
                rest = &rest[len..];
                if token >= FIRST_TOKEN + 3 {
                    rest = rest.strip_prefix(' ').unwrap_or(rest);
                }
                (last_token, in_name, def_fn_args) = (token, false, false);
                continue;
            }
            if c.is_ascii_digit() || c == '.' {
                let (value, len) = parse_number(rest, last_token == BIN)?;
                out.extend(rest[..len].bytes());
                out.push(NUMBER);
                out.extend(encode_number(value)?);
                rest = &rest[len..];
                last_token = 0;
                continue;
            }
        }

        rest = push_char(rest, &mut out)?;
        in_name = c.is_ascii_alphanumeric();
        match c {
            '"' => in_string = true,
            '(' if last_token == DEF_FN => def_fn_args = true,
            ')' => def_fn_args = false,
            _ => {}
        }
        if def_fn_args && c.is_ascii_alphabetic() {
            // The ROM reserves room for each argument's value.
            if let Some(after) = rest.strip_prefix('$') {
                out.push(b'$');
                rest = after;
            }
            out.extend([NUMBER, 0, 0, 0, 0, 0]);
        }
    }
    ensure!(!in_string, "a closing \" is missing");
    out.push(NEWLINE);
    Ok(out)
}

/// Finds the longest keyword at the start of `text`: its token and text length.
fn match_token(text: &str) -> Option<(u8, usize)> {
    let tokens = TOKENS.iter().zip(FIRST_TOKEN..=u8::MAX).map(|(w, t)| (*w, t));
    let aliases = ALIASES.iter().map(|(alias, word)| {
        let index = TOKENS.iter().position(|w| w == word).unwrap();
        (*alias, FIRST_TOKEN + index as u8)
    });
    tokens
        .chain(aliases)
        .filter(|(word, _)| {
            text.strip_prefix(word).is_some_and(|after| {
                !word.ends_with(|c: char| c.is_ascii_alphabetic())
                    || !after.starts_with(|c: char| c.is_ascii_alphabetic())
            })
        })
        .max_by_key(|(word, _)| word.len())
        .map(|(word, token)| (token, word.len()))
}

/// Appends the Spectrum byte for the next character or escape; returns the rest.
fn push_char<'a>(text: &'a str, out: &mut Vec<u8>) -> Result<&'a str> {
    let c = text.chars().next().context("unexpected end of line")?;
    let rest = &text[c.len_utf8()..];
    if c == '\\' {
        if let Some(after) = rest.strip_prefix('{') {
            let (value, after) = after.split_once('}').context("\\{ without }")?;
            out.push(value.parse().with_context(|| format!("bad code \\{{{value}}}"))?);
            return Ok(after);
        }
        out.push(match rest.bytes().next() {
            Some(b'\\') => b'\\',
            Some(udg @ b'a'..=b'u') => udg - b'a' + 0x90,
            _ => bail!("unknown code after \\ (write \\\\ for a backslash)"),
        });
        return Ok(&rest[1..]);
    }
    out.push(match c {
        '£' => 0x60,
        '©' => 0x7f,
        ' '..='~' if c != '`' => c as u8,
        _ => match BLOCKS.iter().position(|b| *b == c) {
            Some(index) => 0x81 + index as u8,
            None => bail!("the Spectrum has no character '{c}'"),
        },
    });
    Ok(rest)
}

/// Reads the number at the start of `text`: its value and text length.
fn parse_number(text: &str, binary: bool) -> Result<(f64, usize)> {
    let b = text.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut len = digits(0);
    if binary {
        let value = u16::from_str_radix(&text[..len], 2).context("bad BIN number")?;
        return Ok((value.into(), len));
    }
    if b.get(len) == Some(&b'.') {
        len += 1;
        len += digits(len);
    }
    if matches!(b.get(len), Some(b'e' | b'E')) {
        let sign = matches!(b.get(len + 1), Some(b'+' | b'-')) as usize;
        let exponent = digits((len + 1 + sign).min(b.len()));
        if exponent > 0 {
            len += 1 + sign + exponent;
        }
    }
    let value = text[..len]
        .parse()
        .with_context(|| format!("bad number {}", &text[..len]))?;
    Ok((value, len))
}

/// Encodes a non-negative number in the ROM's 5-byte format.
fn encode_number(value: f64) -> Result<[u8; 5]> {
    if value.fract() == 0.0 && value <= 65535.0 {
        let [lo, hi] = (value as u16).to_le_bytes();
        return Ok([0, 0, lo, hi, 0]);
    }
    // Scale to a mantissa in 0.5..1.
    let (mut mantissa, mut exponent) = (value, 0i32);
    while mantissa >= 1.0 && exponent < 128 {
        mantissa /= 2.0;
        exponent += 1;
    }
    while mantissa < 0.5 && exponent > -128 {
        mantissa *= 2.0;
        exponent -= 1;
    }
    let mut bits = (mantissa * 4294967296.0).round() as u64;
    if bits == 1 << 32 {
        bits >>= 1;
        exponent += 1;
    }
    ensure!((-127..=127).contains(&exponent), "number out of range");
    let m = (bits as u32 & 0x7fff_ffff).to_be_bytes(); // the top bit is the sign
    Ok([(exponent + 128) as u8, m[0], m[1], m[2], m[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(line: &str) -> Vec<u8> {
        from_text(line).unwrap().bytes[4..].to_vec()
    }

    #[test]
    fn encodes_a_line_like_the_rom() {
        let program = from_text("10 PRINT 5").unwrap();
        let expected = [0, 10, 9, 0, 0xf5, b'5', 0x0e, 0, 0, 5, 0, 0, 0x0d];
        assert_eq!(program.bytes, expected);
        assert_eq!(program.first_line, 10);
    }

    #[test]
    fn encodes_floats() {
        assert_eq!(encode_number(0.5).unwrap(), [0x80, 0, 0, 0, 0]);
        assert_eq!(encode_number(0.1).unwrap(), [0x7d, 0x4c, 0xcc, 0xcc, 0xcd]);
        assert_eq!(encode_number(65536.0).unwrap(), [0x91, 0, 0, 0, 0]);
        assert!(encode_number(1e39).is_err());
    }

    #[test]
    fn listings_survive_a_round_trip() {
        for listing in [
            "10 LET N=INT (RND*100)\n",
            "20 IF Q$=\"ja\" THEN GO TO 10\n",
            "30 REM PRINT \"hi: TO 5\n",
            "40 PRINT AT 3,4; INK 2;\"\\{16}\\{2}▛█£©\\a\\\\\": BEEP .5,1e-1\n",
            "50 DEF FN a(x,b$)=x+LEN b$\n",
            "60 LET a1=BIN 101: LET total=PI*2\n",
            "70 IF A<>B AND C>=2 OR NOT D THEN STOP\n",
            "80 PRINT  5  AND 1\n",
        ] {
            let program = from_text(listing).unwrap();
            assert_eq!(to_text(&program.bytes).unwrap(), listing);
        }
    }

    #[test]
    fn tells_the_pieces_of_a_line_apart() {
        use Kind::*;
        let cases: [(&str, &[(Kind, &str)]); 14] = [
            (
                "10 PRINT \"GO TO 10\";5",
                &[(LineNumber, "10"), (Keyword, "PRINT"), (String, "\"GO TO 10\""), (Number, "5")],
            ),
            ("20 REM PRINT 5", &[(LineNumber, "20"), (Keyword, "REM"), (Comment, " PRINT 5")]),
            ("20 REM \"a\": TO", &[(LineNumber, "20"), (Keyword, "REM"), (Comment, " \"a\": TO")]),
            ("20 REM", &[(LineNumber, "20"), (Keyword, "REM")]),
            ("30 LET a1=7", &[(LineNumber, "30"), (Keyword, "LET"), (Number, "7")]),
            (
                "40 LET a=BIN 00111100",
                &[(LineNumber, "40"), (Keyword, "LET"), (Keyword, "BIN"), (Number, "00111100")],
            ),
            (
                "50 BEEP .5,1.25",
                &[(LineNumber, "50"), (Keyword, "BEEP"), (Number, ".5"), (Number, "1.25")],
            ),
            (
                "50 PRINT 1e5-2E-3+.5e+2",
                &[
                    (LineNumber, "50"),
                    (Keyword, "PRINT"),
                    (Number, "1e5"),
                    (Number, "2E-3"),
                    (Number, ".5e+2"),
                ],
            ),
            (
                "60 PRINT \"\\{16}\\{2}▛█ £©\\a\\\\\";\\{17}\\{6}5",
                &[
                    (LineNumber, "60"),
                    (Keyword, "PRINT"),
                    (String, "\"\\{16}\\{2}▛█ £©\\a\\\\\""),
                    (Number, "5"),
                ],
            ),
            (
                "60 PRINT \"sag \"\"TO\"\" 5\"",
                &[(LineNumber, "60"), (Keyword, "PRINT"), (String, "\"sag \"\"TO\"\" 5\"")],
            ),
            (
                "70 DEF FN a(x,b$)=x+LEN b$+1",
                &[(LineNumber, "70"), (Keyword, "DEF FN"), (Keyword, "LEN"), (Number, "1")],
            ),
            (
                "80 IF a<>b THEN GO TO 10",
                &[
                    (LineNumber, "80"),
                    (Keyword, "IF"),
                    (Keyword, "<>"),
                    (Keyword, "THEN"),
                    (Keyword, "GO TO"),
                    (Number, "10"),
                ],
            ),
            (
                "80 FOR n=1 TO 9: STOP",
                &[
                    (LineNumber, "80"),
                    (Keyword, "FOR"),
                    (Number, "1"),
                    (Keyword, "TO"),
                    (Number, "9"),
                    (Keyword, "STOP"),
                ],
            ),
            (
                "90 PRINT INKEY$;PI",
                &[(LineNumber, "90"), (Keyword, "PRINT"), (Keyword, "INKEY$"), (Keyword, "PI")],
            ),
        ];
        for (listing, expected) in cases {
            let program = from_text(listing).unwrap().bytes;
            let lines = to_lines(&program).unwrap();
            let [line] = lines.as_slice() else { panic!("{listing} is not one line") };
            let highlighted: Vec<_> = line
                .iter()
                .filter(|(kind, _)| *kind != Plain)
                .map(|(kind, text)| (*kind, text.as_str()))
                .collect();
            assert_eq!(highlighted, expected, "{listing}");
            let joined: std::string::String = line.iter().map(|(_, text)| text.as_str()).collect();
            assert_eq!(joined, listing);
            assert_eq!(to_text(&program).unwrap(), format!("{listing}\n"));
        }
    }

    #[test]
    fn keyword_bytes_in_a_comment_belong_to_it() {
        let print = 0xf5;
        let program = [0, 10, 4, 0, REM, b'a', print, NEWLINE];
        let expected = vec![
            (Kind::LineNumber, "10".into()),
            (Kind::Plain, " ".into()),
            (Kind::Keyword, "REM".into()),
            (Kind::Comment, " a PRINT".into()),
        ];
        assert_eq!(to_lines(&program).unwrap(), [expected]);
        assert_eq!(to_text(&program).unwrap(), "10 REM a PRINT\n");
    }

    #[test]
    fn hides_values_only_where_the_rom_does() {
        assert!(!body("10 PRINT \"5\"").contains(&NUMBER));
        assert!(!body("10 REM 5").contains(&NUMBER));
        let def = body("10 DEF FN a(x)=x");
        assert_eq!(def[..4], [DEF_FN, b'a', b'(', b'x']);
        assert_eq!(def[4..10], [NUMBER, 0, 0, 0, 0, 0]);
        assert_eq!(body("10 LET a1=2").iter().filter(|b| **b == NUMBER).count(), 1);
        assert_eq!(body("10 LET a=BIN 101")[8..13], [0, 0, 5, 0, 0]);
    }

    #[test]
    fn keywords_need_word_boundaries() {
        assert_eq!(body("10 LET TOTAL=A")[1..], *b"TOTAL=A\r");
        assert_eq!(body("10 GOTO 5"), body("10 GO TO 5"));
        assert_eq!(body("10 LET N=INT(RND*9)"), body("10 LET N=INT (RND*9)"));
    }

    #[test]
    fn explains_mistakes() {
        for bad in ["PRINT 1", "10 print 1", "10 PRINT \"a", "10 PRINT \"ö\"", ""] {
            assert!(from_text(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn repository_programs_convert() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../programs");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "bas") {
                let program = from_text(&std::fs::read_to_string(&path).unwrap())
                    .unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
                let listing = to_text(&program.bytes).unwrap();
                assert_eq!(from_text(&listing).unwrap().bytes, program.bytes);
            }
        }
    }
}
