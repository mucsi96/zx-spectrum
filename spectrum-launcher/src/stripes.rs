//! The rainbow flash from the corner of the ZX Spectrum's case.

use std::io::Write;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::widgets::Widget;

const RED: Color = Color::Rgb(255, 0, 0);
pub const YELLOW: Color = Color::Rgb(255, 255, 0);
pub const GREEN: Color = Color::Rgb(0, 255, 0);
pub const CYAN: Color = Color::Rgb(0, 255, 255);

const COLOURS: [Color; 4] = [RED, YELLOW, GREEN, CYAN];
const STRIPE_WIDTH: u16 = 5;
const RIGHT_MARGIN: u16 = 3;

/// A black bar with the four diagonal stripes at its right end.
pub struct Stripes;

impl Widget for Stripes {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Half blocks give two roughly square pixels per character, so moving
        // one column per pixel row makes a clean diagonal.
        let pixel_rows = area.height * 2;
        let width = STRIPE_WIDTH * COLOURS.len() as u16 + pixel_rows + RIGHT_MARGIN;
        let start = area.width.saturating_sub(width);
        let colour = |x: u16, y: u16| {
            let shift = start + pixel_rows - y;
            x.checked_sub(shift)
                .and_then(|x| COLOURS.get((x / STRIPE_WIDTH) as usize))
                .copied()
                .unwrap_or(Color::Black)
        };
        for y in 0..area.height {
            for x in 0..area.width {
                buf[(area.x + x, area.y + y)]
                    .set_char('▀')
                    .set_fg(colour(x, y * 2))
                    .set_bg(colour(x, y * 2 + 1));
            }
        }
    }
}

/// Gives the Linux text console, which has only 16 colours and a brown
/// "yellow", the Spectrum's bright ones. Other terminals show them already.
pub fn set_console_palette() -> std::io::Result<()> {
    if std::env::var_os("TERM").is_some_and(|term| term == "linux") {
        let mut out = std::io::stdout();
        for (index, rgb) in [(1, "ff0000"), (2, "00ff00"), (3, "ffff00"), (6, "00ffff")] {
            // The normal colour (backgrounds) and its bright twin (text).
            write!(out, "\x1b]P{index:X}{rgb}\x1b]P{:X}{rgb}", index + 8)?;
        }
        out.flush()?;
    }
    Ok(())
}
