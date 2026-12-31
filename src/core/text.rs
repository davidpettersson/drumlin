// Copyright 2026 David Pettersson
// SPDX-License-Identifier: Apache-2.0

//! Text measurement from embedded Helvetica metrics, so layout needs no font
//! files and gives identical output on every platform.
//!
//! A drawing in the `lettering` style draws its text as pen strokes, so it
//! measures with the lettering's own advance widths (`core::lettering`). Every
//! measure is therefore a method of a `Face`, which a drawing's style gives
//! (`Style::face`).

use super::lettering;

pub const FONT: f64 = 13.0;
pub const SMALL: f64 = 11.0;
pub const TITLE: f64 = 16.0;

const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278,
    278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
    667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556,
    556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Bold,
}

/// What text is measured and drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    /// A browser font with Helvetica metrics, set as SVG `<text>`.
    #[default]
    Helvetica,
    /// drumlin's single-stroke lettering, drawn as pen strokes.
    Lettering,
}

impl Face {
    /// The width of `s` at `size` px in `weight`. In lettering the size picks
    /// the hand: names, small text or the title.
    pub fn width(self, s: &str, size: f64, weight: Weight) -> f64 {
        match self {
            Face::Helvetica => helvetica_width(s, size, weight),
            Face::Lettering => lettering::width(s, lettering::Hand::for_size(size)),
        }
    }

    /// The width of `s` in the small style (`TextStyle::Small`): labels,
    /// keywords and other secondary text.
    pub fn small_width(self, s: &str) -> f64 {
        self.width(s, SMALL, Weight::Regular)
    }

    /// The width of `s` in the name style (`TextStyle::Name`): the bold names
    /// of shapes.
    pub fn name_width(self, s: &str) -> f64 {
        self.width(s, FONT, Weight::Bold)
    }

    /// The width of `s` in the keyword style (`TextStyle::Keyword`): a name's
    /// size and weight in Helvetica, lower case in lettering.
    pub fn keyword_width(self, s: &str) -> f64 {
        match self {
            Face::Helvetica => helvetica_width(s, FONT, Weight::Bold),
            Face::Lettering => lettering::width(s, lettering::Hand::Keyword),
        }
    }

    /// Greedy word wrap. A word wider than `max` keeps its own line.
    pub fn wrap(self, s: &str, size: f64, max: f64) -> Vec<String> {
        s.split_whitespace().fold(vec![String::new()], |mut lines, word| {
            let last = lines.last_mut().unwrap();
            let candidate = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
            if last.is_empty() || self.width(&candidate, size, Weight::Regular) <= max {
                *last = candidate;
            } else {
                lines.push(word.to_string());
            }
            lines
        })
    }
}

fn helvetica_width(s: &str, size: f64, weight: Weight) -> f64 {
    let units: f64 = s
        .chars()
        .map(|c| match c as usize {
            code @ 32..=126 => WIDTHS[code - 32] as f64,
            _ => 600.0,
        })
        .sum();
    let factor = match weight {
        Weight::Regular => 1.0,
        Weight::Bold => 1.07,
    };
    units / 1000.0 * size * factor
}

/// `s` as XML text. XML 1.0 has no way to write most control characters, not
/// even as references, so each becomes U+FFFD, the replacement character.
pub fn escape(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut out, c| {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ if in_xml(c) => out.push(c),
            _ => out.push(char::REPLACEMENT_CHARACTER),
        }
        out
    })
}

/// Whether an XML 1.0 document may hold `c` (the `Char` production).
fn in_xml(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{fffd}' | '\u{10000}'..)
}

/// `escape` for an attribute value in double quotes.
pub fn escape_attribute(s: &str) -> String {
    escape(s).replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Helvetica measure is the one drumlin always had: these widths are
    /// what every default drawing is laid out with.
    #[test]
    fn the_default_face_measures_as_before() {
        let face = Face::default();
        assert_eq!(face.width("Order Service", FONT, Weight::Bold), 6168.0 / 1000.0 * 13.0 * 1.07);
        assert_eq!(Face::Helvetica.small_width("\u{ab}x\u{bb}"), 1700.0 / 1000.0 * 11.0);
        assert_eq!(Face::Helvetica.name_width("A"), helvetica_width("A", FONT, Weight::Bold));
    }

    #[test]
    fn escaped_text_holds_only_what_xml_allows() {
        assert_eq!(escape("a<b> & \"c\"\t\u{e9}\u{1f600}"), "a&lt;b&gt; &amp; \"c\"\t\u{e9}\u{1f600}");
        assert_eq!(escape_attribute("a \"b\"\u{8}"), "a &quot;b&quot;\u{fffd}");
        assert_eq!(escape("\0\u{1b}[1m\u{b}\u{ffff}"), "\u{fffd}\u{fffd}[1m\u{fffd}\u{fffd}");
        // A replaced character keeps the width its text was laid out with.
        assert_eq!(Face::Helvetica.width("a\u{1}", FONT, Weight::Bold), Face::Helvetica.width("a\u{fffd}", FONT, Weight::Bold));
    }

    #[test]
    fn lettering_measures_its_own_letters() {
        let small = Face::Lettering.small_width("Ab");
        assert_eq!(small, lettering::width("Ab", lettering::Hand::Small));
        assert_ne!(small, Face::Helvetica.small_width("Ab"));
    }
}
