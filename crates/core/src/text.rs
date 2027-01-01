//! Converts between bytes on disk and the `\n`-only text the editor uses,
//! without touching the bytes of lines that were not edited.

use similar::{Algorithm, DiffOp, capture_diff_slices};

const BOM: &[u8] = b"\xef\xbb\xbf";

pub struct Decoded {
    bom: bool,
    /// Each line with its ending, which is empty for the last line.
    lines: Vec<(String, &'static str)>,
}

pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(body) => (true, body),
        None => (false, bytes),
    };
    if body.contains(&0) {
        return Err("This is not a text file".into());
    }
    let text = std::str::from_utf8(body)
        .map_err(|_| "This file is not UTF-8, which plainview cannot open yet".to_string())?;
    Ok(Decoded { bom, lines: split(text) })
}

fn split(text: &str) -> Vec<(String, &'static str)> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\r', '\n']) {
        let ending = match &rest[at..] {
            tail if tail.starts_with("\r\n") => "\r\n",
            tail if tail.starts_with('\r') => "\r",
            _ => "\n",
        };
        lines.push((rest[..at].to_string(), ending));
        rest = &rest[at + ending.len()..];
    }
    lines.push((rest.to_string(), ""));
    lines
}

impl Decoded {
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self.lines.iter().map(|(line, _)| line.as_str()).collect();
        lines.join("\n")
    }

    /// Encodes edited text, keeping the byte order mark and line endings.
    pub fn encode(&self, text: &str) -> Vec<u8> {
        let count = |ending| self.lines.iter().filter(|(_, e)| *e == ending).count();
        let (lf, crlf, cr) = (count("\n"), count("\r\n"), count("\r"));
        let usual = if crlf > lf && crlf >= cr {
            "\r\n"
        } else if cr > lf {
            "\r"
        } else {
            "\n"
        };
        let edited = split(text);
        let mut endings = vec![usual; edited.len()];
        let mixed = [lf, crlf, cr].iter().filter(|n| **n > 0).count() > 1;
        if mixed {
            let old: Vec<&str> = self.lines.iter().map(|(line, _)| line.as_str()).collect();
            let new: Vec<&str> = edited.iter().map(|(line, _)| line.as_str()).collect();
            for op in capture_diff_slices(Algorithm::Patience, &old, &new) {
                let (old_index, new_index, len) = match op {
                    DiffOp::Equal { old_index, new_index, len } => (old_index, new_index, len),
                    DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                        (old_index, new_index, old_len.min(new_len))
                    }
                    _ => continue,
                };
                for i in 0..len {
                    let ending = self.lines[old_index + i].1;
                    if !ending.is_empty() {
                        endings[new_index + i] = ending;
                    }
                }
            }
        }
        let mut bytes = if self.bom { BOM.to_vec() } else { Vec::new() };
        for (i, (line, _)) in edited.iter().enumerate() {
            bytes.extend(line.as_bytes());
            if i + 1 < edited.len() {
                bytes.extend(endings[i].as_bytes());
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(original: &[u8], from: &str, to: &str) -> Vec<u8> {
        let decoded = decode(original).unwrap();
        decoded.encode(&decoded.text().replace(from, to))
    }

    #[test]
    fn unedited_text_round_trips() {
        for bytes in [&b""[..], b"a", b"a\n", b"a\r\nb\r\n", b"\xef\xbb\xbfa\r\n", b"a\rb\nc\r\n\n"] {
            let decoded = decode(bytes).unwrap();
            assert_eq!(decoded.encode(&decoded.text()), bytes);
        }
    }

    #[test]
    fn changing_one_value_leaves_other_bytes_alone() {
        assert_eq!(edit(b"A=1\r\nB=2\r\nC=3", "B=2", "B=x"), b"A=1\r\nB=x\r\nC=3");
        assert_eq!(edit(b"\xef\xbb\xbfA=1\n", "A=1", "A=x"), b"\xef\xbb\xbfA=x\n");
        assert_eq!(edit(b"A=1\nB=2\r\nC=3\n", "B=2", "B=x"), b"A=1\nB=x\r\nC=3\n");
    }

    #[test]
    fn new_lines_use_the_usual_ending() {
        assert_eq!(edit(b"A=1\r\nB=2\r\n", "B=2", "B=2\nC=3"), b"A=1\r\nB=2\r\nC=3\r\n");
        assert_eq!(edit(b"A\r\nB\nC\r\n", "A", "A\nnew"), b"A\r\nnew\r\nB\nC\r\n");
    }

    #[test]
    fn rejects_what_it_cannot_preserve() {
        assert!(decode(b"a\0b").is_err());
        assert!(decode(b"\xff\xfe").is_err());
    }
}
