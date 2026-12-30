//! Shows Markdown on the text console, as lines that already fit its width.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

use crate::stripes;

// Every style names its color: the console stays bright after a bright one until
// the next color, so text without one would look bold. It has no italics either.
const NORMAL: Style = Style::new().fg(Color::Gray);
const BOLD: Style = Style::new().fg(Color::White).add_modifier(Modifier::BOLD);
const HEADING: Style = Style::new().fg(stripes::YELLOW).add_modifier(Modifier::BOLD);
const CODE: Style = Style::new().fg(stripes::GREEN);

/// Between the columns of a table.
const COLUMN_GAP: usize = 2;

type Glyph = (char, Style);

/// What messages can contain, the same on the screen and on paper.
pub fn parse(markdown: &str) -> Parser<'_> {
    Parser::new_ext(markdown, Options::ENABLE_TABLES)
}

/// The text as styled lines. HTML and task lists stay as they are written, and a
/// picture is only its description.
pub fn to_lines(markdown: &str, width: usize) -> Vec<Line<'static>> {
    let mut page = Page { width, ..Page::default() };
    for event in parse(markdown) {
        page.add(event);
    }
    page.lines
}

/// What a list item or quote puts before its lines.
struct Indent {
    /// The bullet or number, until its line is written.
    first: Option<Vec<Glyph>>,
    rest: Vec<Glyph>,
}

/// The lines so far, and where in the text it is.
#[derive(Default)]
struct Page {
    width: usize,
    lines: Vec<Line<'static>>,
    /// The next block needs an empty line before it.
    gap: bool,
    indents: Vec<Indent>,
    /// The number of the next item for each open list, if it has numbers.
    lists: Vec<Option<u64>>,
    /// Of the paragraph, code block or table cell being read.
    text: Vec<Glyph>,
    is_heading: bool,
    /// How many times it is emphasized.
    bold: usize,
    is_code_block: bool,
    /// Of the table being read, with the heads as the first one.
    rows: Vec<Vec<Vec<Glyph>>>,
}

impl Page {
    fn add(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) if self.is_code_block => self.push(&text, CODE),
            Event::Text(text) => self.push(&in_console_font(&text), self.style()),
            Event::Code(code) => self.push(&code, CODE),
            Event::Html(html) | Event::InlineHtml(html) => self.push(&html, self.style()),
            Event::SoftBreak => self.push(" ", self.style()),
            Event::HardBreak => self.push("\n", self.style()),
            Event::Rule => {
                self.begin_block();
                self.write(&line_across(self.free()));
                self.gap = true;
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph | Tag::HtmlBlock | Tag::Table(_) => self.begin_block(),
            Tag::Heading { .. } => {
                self.begin_block();
                self.is_heading = true;
            }
            Tag::CodeBlock(_) => {
                self.begin_block();
                self.is_code_block = true;
            }
            Tag::BlockQuote(_) => {
                self.begin_block();
                self.indents.push(Indent { first: None, rest: glyphs("│ ", NORMAL) });
            }
            Tag::List(number) => {
                self.begin_block();
                self.lists.push(number);
            }
            Tag::Item => {
                self.begin_block();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}. ", *number - 1)
                    }
                    _ => "• ".into(),
                };
                let rest = glyphs(&" ".repeat(marker.chars().count()), NORMAL);
                self.indents.push(Indent { first: Some(glyphs(&marker, NORMAL)), rest });
            }
            Tag::TableHead => {
                self.rows.push(Vec::new());
                self.bold += 1;
            }
            Tag::TableRow => self.rows.push(Vec::new()),
            Tag::Strong | Tag::Emphasis => self.bold += 1,
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => {
                self.write_text();
                self.gap = true;
            }
            TagEnd::Heading(_) => {
                self.write_text();
                self.is_heading = false;
                self.gap = true;
            }
            TagEnd::CodeBlock => {
                self.write_text();
                self.is_code_block = false;
                self.gap = true;
            }
            TagEnd::BlockQuote(_) => {
                self.indents.pop();
                self.gap = true;
            }
            TagEnd::List(_) => {
                self.lists.pop();
                // The item around it decides whether the next one gets a gap.
                self.gap |= self.lists.is_empty();
            }
            TagEnd::Item => {
                self.write_text();
                if self.indents.last().is_some_and(|indent| indent.first.is_some()) {
                    self.write(&[]);
                }
                self.indents.pop();
            }
            TagEnd::TableHead => self.bold -= 1,
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.text);
                self.rows.last_mut().expect("a cell is in a row").push(cell);
            }
            TagEnd::Table => {
                self.write_table();
                self.gap = true;
            }
            TagEnd::Strong | TagEnd::Emphasis => self.bold -= 1,
            _ => {}
        }
    }

    fn style(&self) -> Style {
        match (self.is_heading, self.bold) {
            (true, _) => HEADING,
            (false, 0) => NORMAL,
            (false, _) => BOLD,
        }
    }

    fn push(&mut self, text: &str, style: Style) {
        self.text.extend(glyphs(text, style));
    }

    /// Writes what comes before: the text of an item without paragraphs, which
    /// ends only here, and the gap.
    fn begin_block(&mut self) {
        self.write_text();
        if std::mem::take(&mut self.gap) {
            self.write(&[]);
        }
    }

    fn write_text(&mut self) {
        let text = std::mem::take(&mut self.text);
        if text.is_empty() {
            return;
        }
        // The last line of a block has a line break too.
        let text = match &text[..] {
            [text @ .., ('\n', _)] => text,
            text => text,
        };
        let split = if self.is_code_block { cut } else { wrap };
        for line in text.split(|(char, _)| *char == '\n') {
            for row in split(line, self.free()) {
                self.write(row);
            }
        }
    }

    fn write_table(&mut self) {
        let rows = std::mem::take(&mut self.rows);
        let columns = rows.first().map_or(0, Vec::len);
        let gaps = COLUMN_GAP * columns.saturating_sub(1);
        let mut widths: Vec<usize> = (0..columns)
            .map(|column| rows.iter().map(|row| width_of(&row[column])).max().unwrap_or(0))
            .collect();
        while widths.iter().sum::<usize>() + gaps > self.free() {
            match widths.iter_mut().max() {
                Some(widest) if *widest > 1 => *widest -= 1,
                _ => break,
            }
        }
        for (index, row) in rows.iter().enumerate() {
            let cells: Vec<_> =
                row.iter().zip(&widths).map(|(cell, width)| wrap(cell, *width)).collect();
            for line in 0..cells.iter().map(Vec::len).max().unwrap_or(0) {
                let mut glyphs = Vec::new();
                let mut start = 0;
                for (cell, width) in cells.iter().zip(&widths) {
                    if let Some(part) = cell.get(line).filter(|part| !part.is_empty()) {
                        let padding = start - width_of(&glyphs).min(start);
                        glyphs.extend(std::iter::repeat_n((' ', NORMAL), padding));
                        glyphs.extend_from_slice(part);
                    }
                    start += width + COLUMN_GAP;
                }
                self.write(&glyphs);
            }
            if index == 0 {
                self.write(&line_across(widths.iter().sum::<usize>() + gaps));
            }
        }
    }

    /// The columns that the indents leave free.
    fn free(&self) -> usize {
        let used: usize = self.indents.iter().map(|indent| width_of(&indent.rest)).sum();
        self.width.saturating_sub(used)
    }

    fn write(&mut self, content: &[Glyph]) {
        let mut line = Vec::new();
        for indent in &mut self.indents {
            line.extend(indent.first.take().unwrap_or_else(|| indent.rest.clone()));
        }
        let line = if content.is_empty() {
            trim_end(&line)
        } else {
            line.extend_from_slice(content);
            &line
        };
        let spans = line.chunk_by(|(_, a), (_, b)| a == b).map(|glyphs| {
            Span::styled(glyphs.iter().map(|(char, _)| char).collect::<String>(), glyphs[0].1)
        });
        self.lines.push(spans.collect());
    }
}

/// Replaces what is common in German texts but missing in the console's font.
pub fn in_console_font(text: &str) -> String {
    text.replace(['„', '“', '”'], "\"")
        .replace(['‚', '‘', '’'], "'")
        .replace(['–', '—'], "-")
        .replace('…', "...")
}

fn glyphs(text: &str, style: Style) -> Vec<Glyph> {
    text.replace('\t', "    ")
        .chars()
        .filter(|char| *char == '\n' || !char.is_control())
        .map(|char| (char, style))
        .collect()
}

fn line_across(width: usize) -> Vec<Glyph> {
    vec![('─', NORMAL); width]
}

fn width_of(glyphs: &[Glyph]) -> usize {
    glyphs.iter().map(|(char, _)| char.width().unwrap_or(0)).sum()
}

/// How many glyphs fit into this width, but at least one so that it goes on.
fn fitting(glyphs: &[Glyph], width: usize) -> usize {
    let mut used = 0;
    let fits = |(char, _): &&Glyph| {
        used += char.width().unwrap_or(0);
        used <= width
    };
    glyphs.iter().take_while(fits).count().max(1).min(glyphs.len())
}

/// Breaks a line wherever it is full, so that nothing is lost.
fn cut(mut line: &[Glyph], width: usize) -> Vec<&[Glyph]> {
    let mut rows = Vec::new();
    loop {
        let (row, rest) = line.split_at(fitting(line, width));
        rows.push(row);
        if rest.is_empty() {
            return rows;
        }
        line = rest;
    }
}

/// Breaks a line between words, or inside a word that is too long for a row.
fn wrap(mut line: &[Glyph], width: usize) -> Vec<&[Glyph]> {
    let mut rows = Vec::new();
    loop {
        let full = fitting(line, width);
        if full == line.len() {
            rows.push(line);
            return rows;
        }
        // The space after the last word may be the one that no longer fits.
        let space = line[..=full].iter().rposition(|(char, _)| *char == ' ');
        let row = space.map(|end| trim_end(&line[..end])).filter(|row| !row.is_empty());
        let row = row.unwrap_or(&line[..full]);
        rows.push(row);
        let rest = &line[row.len()..];
        let spaces = rest.iter().take_while(|(char, _)| *char == ' ').count();
        line = &rest[spaces..];
        if line.is_empty() {
            return rows;
        }
    }
}

fn trim_end(line: &[Glyph]) -> &[Glyph] {
    let end = line.iter().rposition(|(char, _)| *char != ' ').map_or(0, |last| last + 1);
    &line[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines as text, with what is styled in brackets: `h(heading)`,
    /// `b(bold)` and `c(code)`.
    fn shown(markdown: &str, width: usize) -> Vec<String> {
        let mark = |span: &Span| {
            let text = &span.content;
            match span.style {
                NORMAL => text.to_string(),
                HEADING => format!("h({text})"),
                BOLD => format!("b({text})"),
                CODE => format!("c({text})"),
                other => panic!("{text} has the unknown style {other:?}"),
            }
        };
        let lines = to_lines(markdown, width);
        for line in &lines {
            assert!(line.width() <= width, "{line} is wider than {width}");
        }
        lines.iter().map(|line| line.iter().map(mark).collect()).collect()
    }

    /// Checks what is shown for each text when 20 columns are free.
    fn check(cases: &[(&str, &[&str])]) {
        for (markdown, expected) in cases {
            assert_eq!(shown(markdown, 20), *expected, "{markdown}");
        }
    }

    #[test]
    fn elements() {
        check(&[
            ("", &[]),
            ("# Eins", &["h(Eins)"]),
            ("### Drei\nText", &["h(Drei)", "", "Text"]),
            ("a **b** *c*.", &["a b(b) b(c)."]),
            ("eins\n\nzwei", &["eins", "", "zwei"]),
            ("eins\nzwei", &["eins zwei"]),
            ("eins  \nzwei", &["eins", "zwei"]),
            ("Tipp `RUN` ein", &["Tipp c(RUN) ein"]),
            ("**Nimm `A`**", &["b(Nimm )c(A)"]),
            ("a\n\n---\n\nb", &["a", "", "────────────────────", "", "b"]),
            ("______", &["────────────────────"]),
            ("[Seite](https://example.com)", &["Seite"]),
        ]);
    }

    #[test]
    fn quotes() {
        check(&[
            ("> eins\n>\n> zwei\n\ndrei", &["│ eins", "│", "│ zwei", "", "drei"]),
            ("> - eins\n> - zwei", &["│ • eins", "│ • zwei"]),
            ("> Das ist ein langer Tipp", &["│ Das ist ein langer", "│ Tipp"]),
        ]);
    }

    #[test]
    fn lists() {
        check(&[
            ("Text\n- eins\n- **zwei**\n\nText", &["Text", "", "• eins", "• b(zwei)", "", "Text"]),
            ("9. neun\n10. zehn", &["9. neun", "10. zehn"]),
            ("- eins\n\n- zwei", &["• eins", "", "• zwei"]),
            (
                "- eins\n  - innen\n    1. ganz innen\n- zwei",
                &["• eins", "  • innen", "    1. ganz innen", "• zwei"],
            ),
            ("- eins\n\n  mehr\n- zwei", &["• eins", "", "  mehr", "", "• zwei"]),
            ("- Probier es dreimal aus", &["• Probier es dreimal", "  aus"]),
            ("- eins\n\n  ```\n  RUN\n  ```", &["• eins", "", "  c(RUN)"]),
            ("-\n- zwei", &["•", "• zwei"]),
            ("- [ ] offen", &["• [ ] offen"]),
        ]);
    }

    #[test]
    fn code_keeps_its_lines_and_spaces() {
        check(&[
            (
                "```\n 10 PRINT  \"A  B\"\n\n100 REM „x“ \n```\nText",
                &["c( 10 PRINT  \"A  B\")", "", "c(100 REM „x“ )", "", "Text"],
            ),
            ("```\n**a** <b> # |\n```", &["c(**a** <b> # |)"]),
            // Goes on in the next row, without losing the space at its end.
            ("```\n10 PRINT \"1234567890 1234\"\n```", &["c(10 PRINT \"1234567890)", "c( 1234\")"]),
            ("```\n\tx\n```", &["c(    x)"]),
            ("    10 CLS", &["c(10 CLS)"]),
            ("`A  B`", &["c(A  B)"]),
        ]);
    }

    #[test]
    fn long_lines_break_between_words() {
        check(&[
            ("Der Spectrum rechnet das aus", &["Der Spectrum rechnet", "das aus"]),
            ("Der Spectrum **zeichnet**.", &["Der Spectrum", "b(zeichnet)."]),
            ("12345678901234567890123 x", &["12345678901234567890", "123 x"]),
            ("a 12345678901234567890123", &["a", "12345678901234567890", "123"]),
            ("# Eine sehr lange Überschrift", &["h(Eine sehr lange)", "h(Überschrift)"]),
            // Each takes two columns.
            ("日本語日本語日本語日本語", &["日本語日本語日本語日", "本語"]),
        ]);
    }

    #[test]
    fn tables() {
        check(&[
            (
                "| Zeichen | ist |\n|---|---|\n| `<` | klein |\n| `<>` | |\n\nText",
                &[
                    "b(Zeichen)  b(ist)",
                    "──────────────",
                    "c(<)        klein",
                    "c(<>)",
                    "",
                    "Text",
                ],
            ),
            // The widest column gives way.
            (
                "| A | Bedeutung |\n|---|---|\n| 1 | ist genau so groß wie |\n| 2 | x |",
                &[
                    "b(A)  b(Bedeutung)",
                    "────────────────────",
                    "1  ist genau so groß",
                    "   wie",
                    "2  x",
                ],
            ),
        ]);
    }

    #[test]
    fn html_and_pictures_are_only_text() {
        check(&[
            ("a <b>x</b>", &["a <b>x</b>"]),
            ("<script>\nx()\n</script>\n\nText", &["<script>", "x()", "</script>", "", "Text"]),
            ("Hier: ![Ein Drache](https://example.com/a.png)", &["Hier: Ein Drache"]),
        ]);
    }

    #[test]
    fn characters_the_console_font_lacks() {
        check(&[
            ("„Ja“ – ‚so‘ — nun…", &["\"Ja\" - 'so' - nun..."]),
            ("a\u{1b}[31mb", &["a[31mb"]),
        ]);
    }

    #[test]
    fn hardly_any_room() {
        assert_eq!(shown("ab", 1), ["a", "b"]);
        // Nothing fits, but it still ends.
        to_lines("> - 日本\n\n| a | b |\n|---|---|\n| c | d |", 0);
    }
}
