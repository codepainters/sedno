//! The Meritum's character set, from its character generator ROM (IC72): ASCII
//! `20`–`5F` with uppercase letters only, and the Polish capitals at some of the
//! lowercase positions. The rest of `60`–`7F` is blank, `80`–`BF` are graphics.

/// Shown for characters the Meritum can't display.
const UNKNOWN: u8 = b'?';

/// One byte per character, so the length in bytes is the length in characters.
pub fn to_meritum(s: &str) -> Vec<u8> {
    s.chars().map(meritum_char).collect()
}

fn meritum_char(c: char) -> u8 {
    match c {
        ' '..='_' => c as u8,
        'a'..='z' => c.to_ascii_uppercase() as u8,
        'Ą' | 'ą' => 0x61,
        'Ć' | 'ć' => 0x63,
        'Ę' | 'ę' => 0x65,
        'Ł' | 'ł' => 0x6C,
        'Ń' | 'ń' => 0x6E,
        'Ó' | 'ó' => 0x6F,
        'Ś' | 'ś' => 0x73,
        'Ź' | 'ź' => 0x78,
        'Ż' | 'ż' => 0x7A,
        _ => UNKNOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii() {
        assert_eq!(to_meritum(" Games_1 [A-Z]?"), b" GAMES_1 [A-Z]?");
        assert_eq!(to_meritum("cp/m 2.2.dsk"), b"CP/M 2.2.DSK");
    }

    #[test]
    fn polish_letters() {
        let codes = [0x61, 0x63, 0x65, 0x6C, 0x6E, 0x6F, 0x73, 0x78, 0x7A];
        assert_eq!(to_meritum("ĄĆĘŁŃÓŚŹŻ"), codes);
        assert_eq!(to_meritum("ąćęłńóśźż"), codes);
        assert_eq!(to_meritum("Żółw"), [0x7A, 0x6F, 0x6C, b'W']);
    }

    #[test]
    fn others_are_unknown() {
        assert_eq!(to_meritum("`{|}~\t\u{7f}éß€"), b"??????????");
    }
}
