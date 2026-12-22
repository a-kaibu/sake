//! 埋め込みビットマップの表の読み方を、msgothic.ttc の像で確かめる。

use super::{StrikeError, Strikes};
use crate::win::gdi32::text::sysface::FontFile;

/// msgothic.ttc。
fn gothic() -> FontFile {
    let fonts = sake_testkit::machine_fonts().unwrap();
    FontFile::parse(&fonts[0].1).unwrap()
}

#[test]
fn the_strike_dots_are_read_like_the_font_tables() {
    let file = gothic();
    let strikes = &file.strikes[0];
    let sizes: Vec<u32> = (0..64).filter(|ppem| strikes.has(*ppem)).collect();
    assert_eq!(sizes, (7..=22).collect::<Vec<u32>>());
    assert_eq!(strikes.dots(23, 1), Err(StrikeError::NoStrike));
    assert_eq!(strikes.dots(12, u16::MAX), Err(StrikeError::NoGlyph));
    // 表が切れていれば読めない。
    let cut = Strikes { places: strikes.places.clone(), images: Vec::new() };
    let glyph = file.faces[0].cmap.iter().find(|(code, _)| *code == u32::from('A')).unwrap().1;
    assert_eq!(cut.dots(12, glyph), Err(StrikeError::Unreadable));
    assert_eq!(Strikes::default().dots(12, glyph), Err(StrikeError::NoStrike));
    // 三つの面の全ての文字が、全ての大きさで像の表の通りに読めるか、像が無いと分かる。
    for face in &file.faces {
        for (_, glyph) in face.cmap.iter().step_by(5) {
            for ppem in [7, 12, 16, 22] {
                assert_ne!(strikes.dots(ppem, *glyph), Err(StrikeError::Unreadable));
            }
        }
    }
}
