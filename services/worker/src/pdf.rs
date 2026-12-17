//! A minimal PDF 1.4 writer for report cards: A4 pages with text in the
//! built-in Helvetica / Helvetica-Bold fonts (WinAnsiEncoding, which covers
//! Indonesian and other Latin text) and straight lines. No fonts are
//! embedded and no dependency is needed; characters outside WinAnsi become
//! `?`.

use std::fmt::Write as _;

/// A4 in points.
pub const PAGE_WIDTH: f32 = 595.0;
pub const PAGE_HEIGHT: f32 = 842.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Regular,
    Bold,
}

impl Font {
    fn resource(self) -> &'static str {
        match self {
            Font::Regular => "F1",
            Font::Bold => "F2",
        }
    }
}

/// One page's content stream.
#[derive(Debug, Default, Clone)]
pub struct Page {
    ops: String,
}

impl Page {
    /// Text with its baseline at (`x`, `y`) from the bottom-left corner.
    pub fn text(&mut self, x: f32, y: f32, size: f32, font: Font, text: &str) {
        let _ = writeln!(
            self.ops,
            "BT /{} {size:.1} Tf {x:.2} {y:.2} Td ({}) Tj ET",
            font.resource(),
            escape(&win_ansi(text))
        );
    }

    /// A line of `width` points.
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32) {
        let _ = writeln!(
            self.ops,
            "{width:.2} w {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S"
        );
    }

    /// A light gray filled rectangle (table headers).
    pub fn shade(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let _ = writeln!(self.ops, "q 0.92 g {x:.2} {y:.2} {w:.2} {h:.2} re f Q");
    }
}

/// Pages in order; [`Document::to_bytes`] writes the file.
#[derive(Debug, Default, Clone)]
pub struct Document {
    pub pages: Vec<Page>,
    pub title: String,
}

impl Document {
    pub fn new(title: &str) -> Self {
        Self {
            pages: vec![],
            title: title.to_owned(),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        // Objects: 1 catalog, 2 page tree, 3 + 4 fonts, 5 info, then a page
        // and its content stream per page.
        let pages: &[Page] = if self.pages.is_empty() {
            &[Page { ops: String::new() }]
        } else {
            &self.pages
        };
        let first_page = 6;
        let kids: Vec<String> = (0..pages.len())
            .map(|i| format!("{} 0 R", first_page + 2 * i))
            .collect();
        let mut objects: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids.join(" "),
                pages.len()
            )
            .into_bytes(),
            font_object("Helvetica"),
            font_object("Helvetica-Bold"),
            format!(
                "<< /Title ({}) /Producer (EduTracer) >>",
                escape(&win_ansi(&self.title))
            )
            .into_bytes(),
        ];
        for (i, page) in pages.iter().enumerate() {
            let content_ref = first_page + 2 * i + 1;
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
                     /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_ref} 0 R >>"
                )
                .into_bytes(),
            );
            let stream = page.ops.as_bytes();
            let mut obj = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
            obj.extend_from_slice(stream);
            obj.extend_from_slice(b"\nendstream");
            objects.push(obj);
        }

        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (i, obj) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(obj);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for off in offsets {
            let _ = writeln!(table, "{off:010} 00000 n ");
        }
        let _ = write!(
            table,
            "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        );
        out.extend_from_slice(table.as_bytes());
        out
    }
}

fn font_object(name: &str) -> Vec<u8> {
    format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")
        .into_bytes()
}

/// Windows-1252 bytes of `s`; unmappable characters become `?`.
pub fn win_ansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c {
            '\u{20}'..='\u{7E}' | '\u{A0}'..='\u{FF}' => c as u8,
            '€' => 0x80,
            '‚' => 0x82,
            '„' => 0x84,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            '\t' | '\n' | '\r' => b' ',
            _ => b'?',
        })
        .collect()
}

/// A PDF literal string body: `(`, `)` and `\` escaped, non-ASCII bytes
/// as octal escapes so the content stream stays 7-bit.
pub fn escape(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'(' | b')' | b'\\' => {
                out.push('\\');
                out.push(b as char);
            }
            0x20..=0x7E => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out
}

/// Rough Helvetica width of `text` at `size` (for wrapping and truncating).
pub fn approx_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' => 0.25,
            'f' | 't' | 'r' | ' ' | '(' | ')' | '-' | '/' => 0.33,
            'm' | 'w' | 'M' | 'W' => 0.85,
            c if c.is_ascii_uppercase() => 0.68,
            c if c.is_ascii_digit() => 0.556,
            _ => 0.53,
        })
        .sum::<f32>()
        * size
}

/// Splits `text` into lines no wider than `max_width` at `size`.
pub fn wrap(text: &str, size: f32, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if approx_width(&candidate, size) <= max_width || line.is_empty() {
                line = candidate;
            } else {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            }
        }
        lines.push(line);
    }
    lines
}

/// `text` cut with `…` to fit `max_width`.
pub fn truncate(text: &str, size: f32, max_width: f32) -> String {
    if approx_width(text, size) <= max_width {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if approx_width(&format!("{out}{c}…"), size) > max_width {
            break;
        }
        out.push(c);
    }
    format!("{}…", out.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(pages: usize) -> Vec<u8> {
        let mut d = Document::new("Rapot (Sari)");
        for i in 0..pages {
            let mut p = Page::default();
            p.text(50.0, 800.0, 12.0, Font::Bold, &format!("Halaman {}", i + 1));
            p.line(50.0, 790.0, 545.0, 790.0, 0.5);
            d.pages.push(p);
        }
        d.to_bytes()
    }

    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle)
    }

    #[test]
    fn writes_header_trailer_and_valid_xref_offsets() {
        let bytes = doc(2);
        assert!(bytes.starts_with(b"%PDF-1.4\n"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&bytes);
        let startxref: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(&bytes[startxref..startxref + 4], b"xref");
        // 5 fixed objects + 2 per page.
        assert!(text.contains("xref\n0 10\n"));
        assert!(text.contains("/Count 2"));
        let tail = String::from_utf8(bytes[startxref..].to_vec()).unwrap();
        let entries: Vec<usize> = tail
            .lines()
            .skip(3)
            .take(9)
            .map(|l| l[..10].parse().unwrap())
            .collect();
        for (i, off) in entries.iter().enumerate() {
            let expected = format!("{} 0 obj", i + 1);
            assert_eq!(
                &bytes[*off..*off + expected.len()],
                expected.as_bytes(),
                "object {}",
                i + 1
            );
        }
    }

    #[test]
    fn stream_lengths_match() {
        let bytes = doc(1);
        let text = String::from_utf8_lossy(&bytes);
        let len: usize = text
            .split("/Length ")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let start = find(&bytes, b"stream\n").unwrap() + 7;
        let end = find(&bytes, b"\nendstream").unwrap();
        assert_eq!(end - start, len);
    }

    #[test]
    fn escapes_strings_and_maps_to_win_ansi() {
        assert_eq!(escape(b"a(b)c\\"), "a\\(b\\)c\\\\");
        assert_eq!(win_ansi("Sé – “ok” €"), b"S\xE9 \x96 \x93ok\x94 \x80");
        assert_eq!(win_ansi("日本"), b"??");
        assert_eq!(escape(&win_ansi("é")), "\\351");
        let bytes = doc(1);
        assert!(find(&bytes, b"/Title (Rapot \\(Sari\\))").is_some());
        assert!(find(&bytes, b"/Encoding /WinAnsiEncoding").is_some());
    }

    #[test]
    fn empty_documents_still_have_one_page() {
        let bytes = Document::new("x").to_bytes();
        assert!(find(&bytes, b"/Count 1").is_some());
    }

    #[test]
    fn wraps_and_truncates_by_width() {
        let lines = wrap("satu dua tiga empat lima enam tujuh delapan", 10.0, 60.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| approx_width(l, 10.0) <= 60.0));
        assert_eq!(wrap("a\n\nb", 10.0, 100.0), ["a", "", "b"]);
        let t = truncate("Pendidikan Jasmani, Olahraga dan Kesehatan", 10.0, 80.0);
        assert!(t.ends_with('…') && approx_width(&t, 10.0) <= 80.0, "{t}");
        assert_eq!(truncate("IPA", 10.0, 80.0), "IPA");
    }
}
