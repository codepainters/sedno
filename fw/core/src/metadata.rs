//! Image metadata: an optional INI-style file next to an image, named after the
//! whole image name (`foo.dsk.nfo`), so `foo.dsk` and `foo.img` each have their own.
//!
//! ```ini
//! ; comment lines start with ; or #
//! [image]
//! description = "Some games, enjoy!"
//! ```
//!
//! A value is either quoted, with `\"`, `\\`, `\n` and `\t` escapes and an
//! optional comment after it, or the rest of the line. Unknown sections and keys
//! are ignored, so files written for a newer firmware still work. The same key
//! given twice keeps the last value.

use std::fmt;

pub const METADATA_EXTENSION: &str = ".nfo";
/// Bigger files are ignored.
pub const MAX_METADATA_FILE_SIZE: u64 = 4096;
/// Longer descriptions are cut at a character boundary.
pub const MAX_DESCRIPTION_LENGTH: usize = 128;

const SECTION: &str = "image";
const DESCRIPTION: &str = "description";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageMetadata {
    pub description: Option<String>,
}

/// A line that can't be read; the whole file is ignored then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    /// From 1.
    pub line: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "invalid line {}", self.line)
    }
}

impl std::error::Error for ParseError {}

/// `foo.dsk` → `foo.dsk.nfo`.
pub fn metadata_name(image: &str) -> String {
    format!("{image}{METADATA_EXTENSION}")
}

/// The image name a metadata file name belongs to, ignoring the extension's case.
pub fn image_name_of_nfo(name: &str) -> Option<&str> {
    let stem_end = name
        .len()
        .checked_sub(METADATA_EXTENSION.len())
        .filter(|&i| i > 0 && name.is_char_boundary(i))?;
    name[stem_end..]
        .eq_ignore_ascii_case(METADATA_EXTENSION)
        .then(|| &name[..stem_end])
}

pub fn parse(text: &str) -> Result<ImageMetadata, ParseError> {
    // Windows editors may start the file with a byte order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut section = None;
    let mut description = None;
    for (index, line) in text.lines().enumerate() {
        let error = ParseError { line: index + 1 };
        let line = line.trim();
        if line.is_empty() || line.starts_with([';', '#']) {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            let name = name.strip_suffix(']').ok_or(error)?;
            section = Some(name.trim());
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(error)?;
        let key = key.trim();
        if key.is_empty() {
            return Err(error);
        }
        let value = parse_value(value.trim()).ok_or(error)?;
        if section == Some(SECTION) && key == DESCRIPTION {
            description = Some(value);
        }
    }
    let description = description
        .map(|d| truncate(d.trim(), MAX_DESCRIPTION_LENGTH).to_owned())
        .filter(|d| !d.is_empty());
    Ok(ImageMetadata { description })
}

/// A quoted value, followed by nothing or a comment, or the text as it is.
fn parse_value(text: &str) -> Option<String> {
    let Some(quoted) = text.strip_prefix('"') else {
        return Some(text.to_owned());
    };
    let mut value = String::new();
    let mut chars = quoted.chars();
    loop {
        match chars.next()? {
            '"' => break,
            '\\' => value.push(match chars.next()? {
                '"' => '"',
                '\\' => '\\',
                'n' => '\n',
                't' => '\t',
                _ => return None,
            }),
            c => value.push(c),
        }
    }
    let rest = chars.as_str().trim_start();
    (rest.is_empty() || rest.starts_with([';', '#'])).then_some(value)
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let end = (0..=max)
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn description(text: &str) -> Option<String> {
        parse(text).unwrap().description
    }

    #[test]
    fn descriptions() {
        let cases = [
            (
                "[image]\ndescription = \"Some games, enjoy!\"\n",
                "Some games, enjoy!",
            ),
            (
                "[image]\ndescription = \"Game #1; a=b\" # comment",
                "Game #1; a=b",
            ),
            (
                "[image]\ndescription = \"say \\\"hi\\\" \\\\o/\"",
                "say \"hi\" \\o/",
            ),
            ("[image]\ndescription = \"one\\ntwo\"", "one\ntwo"),
            ("[image]\ndescription = \"  żółw  \"", "żółw"),
            ("[image]\ndescription = Some games; #1", "Some games; #1"),
            ("[image]\ndescription=x=y", "x=y"),
            (
                "\u{feff}[ image ]\r\n  description = \"crlf\"  \r\n",
                "crlf",
            ),
            (
                "; notes\n# more\n[image]\nauthor = me\ndescription = x\n[later]\nz = 1",
                "x",
            ),
            ("[image]\ndescription = a\ndescription = b", "b"),
        ];
        for (text, expected) in cases {
            assert_eq!(description(text).as_deref(), Some(expected), "{text}");
        }
    }

    #[test]
    fn no_description() {
        for text in [
            "",
            "[image]",
            "[other]\ndescription = x",
            "description = top level",
            "[image]\ndescription =",
            "[image]\ndescription = \"  \"",
            "[Image]\nDescription = x", // names are case-sensitive
        ] {
            assert_eq!(description(text), None, "{text}");
        }
    }

    #[test]
    fn invalid_lines() {
        let cases = [
            ("[image", 1),
            ("[image]\ngarbage", 2),
            ("[image]\n = x", 2),
            ("[image]\n\ndescription = \"open", 3),
            ("[image]\ndescription = \"a\" b", 2),
            ("[image]\ndescription = \"\\x\"", 2),
            ("[other]\nkey = \"open", 2), // even outside the section
        ];
        for (text, line) in cases {
            assert_eq!(parse(text), Err(ParseError { line }), "{text}");
        }
    }

    #[test]
    fn long_descriptions_are_cut() {
        let long = "ż".repeat(MAX_DESCRIPTION_LENGTH); // two bytes each
        let cut = description(&format!("[image]\ndescription = a{long}")).unwrap();
        assert_eq!(cut.len(), MAX_DESCRIPTION_LENGTH - 1);
        assert!(cut.starts_with("aż"));
        let exact = "x".repeat(MAX_DESCRIPTION_LENGTH);
        let text = format!("[image]\ndescription = \"{exact}\"");
        assert_eq!(description(&text), Some(exact));
    }

    #[test]
    fn names() {
        assert_eq!(metadata_name("foo.dsk"), "foo.dsk.nfo");
        assert_eq!(image_name_of_nfo("foo.dsk.nfo"), Some("foo.dsk"));
        assert_eq!(image_name_of_nfo("A.DSK.NFO"), Some("A.DSK"));
        assert_eq!(image_name_of_nfo("żółw.img.Nfo"), Some("żółw.img"));
        for other in [".nfo", "nfo", "foo.dsk", "foo.nfox", "żnfo"] {
            assert_eq!(image_name_of_nfo(other), None, "{other}");
        }
    }
}
