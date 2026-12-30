//! Lays a message out as an A4 page, in HTML for WeasyPrint.

use pulldown_cmark::{Event, Tag, TagEnd, html};

use crate::markdown;

const STYLE: &str = include_str!("page.css");

/// The page with this title and Markdown text. It contains no address, because
/// WeasyPrint would load what is there, even files of the Pi.
pub fn to_html(title: &str, text: &str) -> String {
    let title = to_body([Event::Text(title.into())]);
    let text = to_body(markdown::parse(text).filter_map(only_text));
    format!(
        "<!DOCTYPE html>\n<html lang=\"de\">\n\
         <head><meta charset=\"utf-8\"><style>\n{STYLE}</style></head>\n\
         <body><h1 class=\"title\">{title}</h1>\n{text}</body></html>\n"
    )
}

fn to_body<'a>(events: impl IntoIterator<Item = Event<'a>>) -> String {
    let mut body = String::new();
    html::push_html(&mut body, events.into_iter());
    body
}

/// Turns HTML into text, and leaves only the description of a picture and the
/// text of a link.
fn only_text(event: Event) -> Option<Event> {
    match event {
        Event::Html(html) | Event::InlineHtml(html) => Some(Event::Text(html)),
        Event::Start(Tag::HtmlBlock) => Some(Event::Start(Tag::Paragraph)),
        Event::End(TagEnd::HtmlBlock) => Some(Event::End(TagEnd::Paragraph)),
        Event::Start(Tag::Image { .. } | Tag::Link { .. })
        | Event::End(TagEnd::Image | TagEnd::Link) => None,
        event => Some(event),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is on the page below its title.
    fn body(markdown: &str) -> String {
        let html = to_html("Titel", markdown);
        let (_, body) = html.split_once("<h1 class=\"title\">Titel</h1>\n").expect(&html);
        body.strip_suffix("</body></html>\n").expect(body).trim_end().into()
    }

    fn check(cases: &[(&str, &str)]) {
        for (markdown, expected) in cases {
            assert_eq!(body(markdown), *expected, "{markdown}");
        }
    }

    #[test]
    fn elements_of_a_worksheet() {
        check(&[
            ("", ""),
            ("# Eins\n### Drei", "<h1>Eins</h1>\n<h3>Drei</h3>"),
            ("Über **fett** *schräg*", "<p>Über <strong>fett</strong> <em>schräg</em></p>"),
            ("„Ja“ – so…", "<p>„Ja“ – so…</p>"),
            ("Tipp `A  <B` ein", "<p>Tipp <code>A  &lt;B</code> ein</p>"),
            ("- eins\n- zwei", "<ul>\n<li>eins</li>\n<li>zwei</li>\n</ul>"),
            ("3. drei", "<ol start=\"3\">\n<li>drei</li>\n</ol>"),
            ("- [ ] offen", "<ul>\n<li>[ ] offen</li>\n</ul>"),
            ("> Tipp", "<blockquote>\n<p>Tipp</p>\n</blockquote>"),
            ("---", "<hr />"),
            (
                "| Zeichen |\n|---|\n| `<` |",
                "<table><thead><tr><th>Zeichen</th></tr></thead><tbody>\n\
                 <tr><td><code>&lt;</code></td></tr>\n</tbody></table>",
            ),
        ]);
    }

    #[test]
    fn code_keeps_its_lines_and_spaces() {
        check(&[(
            "```\n 10 PRINT  \"A  B\"\n\n100 IF a<b THEN STOP\n```",
            "<pre><code> 10 PRINT  \"A  B\"\n\n100 IF a&lt;b THEN STOP\n</code></pre>",
        )]);
    }

    #[test]
    fn html_is_text() {
        check(&[
            ("a <b>x</b> &amp;", "<p>a &lt;b&gt;x&lt;/b&gt; &amp;</p>"),
            (
                "<script src=\"https://example.com/a.js\">\n</script>\n\nText",
                "<p>&lt;script src=\"https://example.com/a.js\"&gt;\n&lt;/script&gt;\n</p>\n\
                 <p>Text</p>",
            ),
            ("<img src=\"file:///etc/passwd\">", "<p>&lt;img src=\"file:///etc/passwd\"&gt;</p>"),
        ]);
        assert!(to_html("a<b & c", "").contains(">a&lt;b &amp; c</h1>"));
    }

    #[test]
    fn has_no_addresses() {
        check(&[
            (
                "Hier: ![Ein *Drache*](https://example.com/a.png \"x\")",
                "<p>Hier: Ein <em>Drache</em></p>",
            ),
            ("![Bild][b]\n\n[b]: file:///etc/passwd", "<p>Bild</p>"),
            ("[Seite](https://example.com)", "<p>Seite</p>"),
            ("[![Bild](a.png)](b.html)", "<p>Bild</p>"),
        ]);
    }
}
