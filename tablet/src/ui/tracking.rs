//! Letter spacing, which GPUI has none of: a font says how far each letter
//! moves the next one along, so a font with more of that is set wider.

/// The TrueType font with `extra` between letters, in parts of an em. `None` if
/// it can't be read.
pub fn widen(font: &[u8], extra: f32) -> Option<Vec<u8>> {
    let em = word(font, table(font, b"head")? + 18)?;
    let extra = (f32::from(em) * extra).round() as u16;
    let count = word(font, table(font, b"hhea")? + 34)?;
    let widths = table(font, b"hmtx")?;
    let mut wide = font.to_vec();
    // Each is a width and the space on the left, of two bytes each.
    for at in (0..usize::from(count)).map(|i| widths + i * 4) {
        let width = word(font, at)?;
        // Marks that sit on the letter before have no width, and stay there.
        if width > 0 {
            let width = width.saturating_add(extra).to_be_bytes();
            wide.get_mut(at..at + 2)?.copy_from_slice(&width);
        }
    }
    Some(wide)
}

/// Where a table starts.
fn table(font: &[u8], name: &[u8; 4]) -> Option<usize> {
    let count = usize::from(word(font, 4)?);
    let mut entries = font.get(12..)?.as_chunks::<16>().0.iter().take(count);
    let entry = entries.find(|entry| entry.starts_with(name))?;
    let start = u32::from_be_bytes(entry[8..12].try_into().ok()?);
    usize::try_from(start).ok()
}

fn word(font: &[u8], at: usize) -> Option<u16> {
    let bytes = font.get(at..at + 2)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_move_apart_and_nothing_else_changes() {
        let font = include_bytes!("../../assets/fonts/SourceSans3-Regular.ttf");
        let wide = widen(font, 0.025).expect("a font");
        let widths = table(font, b"hmtx").unwrap();
        let count = usize::from(word(font, table(font, b"hhea").unwrap() + 34).unwrap());
        for at in (0..count).map(|i| widths + i * 4) {
            let (before, after) = (word(font, at).unwrap(), word(&wide, at).unwrap());
            assert_eq!(after, if before > 0 { before + 25 } else { 0 });
            assert_eq!(font[at + 2..at + 4], wide[at + 2..at + 4]);
        }
        let end = widths + count * 4;
        assert_eq!(font[..widths], wide[..widths]);
        assert_eq!(font[end..], wide[end..]);
    }

    #[test]
    fn what_is_no_font_is_left_alone() {
        assert_eq!(widen(b"", 0.1), None);
        assert_eq!(widen(b"not a font, but long enough to look at", 0.1), None);
    }
}
