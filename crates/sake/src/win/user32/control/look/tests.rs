//! コントロールの絵の並びの試験 (画素の全体は guest/dxmenu.golden)。

use super::{Color, Mnemonic, edge, mnemonic, rgb};
use crate::win::gdi32::look::Op;
use crate::win::gdi32::surface::Area;

#[test]
fn the_edge_gives_the_corners_to_the_lower_right() {
    let mut ops = Vec::new();
    edge(&mut ops, Area { left: 0, top: 0, right: 4, bottom: 3 }, Color::Hilight3d, Color::DarkShadow3d);
    let mut drawn = [[None; 4]; 3];
    for op in &ops {
        let Op::Fill(area, color) = op else { panic!("縁は色の塗りだけ") };
        for (row, line) in (0i64..).zip(&mut drawn) {
            for (column, slot) in (0i64..).zip(line) {
                if (area.top..area.bottom).contains(&row) && (area.left..area.right).contains(&column) {
                    *slot = Some(*color);
                }
            }
        }
    }
    let (lit, dark) = (Some(rgb(Color::Hilight3d)), Some(rgb(Color::DarkShadow3d)));
    assert_eq!(drawn, [[lit, lit, lit, dark], [lit, None, None, dark], [dark, dark, dark, dark]]);
}

#[test]
fn ampersands_mark_the_next_letter() {
    let of = |text: &[u8]| mnemonic(text, |byte| byte >= 0x81);
    let expect = |text: &[u8], marked| Mnemonic { text: text.to_vec(), marked };
    assert_eq!(of(b"Start &game"), expect(b"Start game", Some((6, 7))));
    assert_eq!(of(b"A && B"), expect(b"A & B", None));
    assert_eq!(of(b"Close"), expect(b"Close", None));
    assert_eq!(of(b"&\x83\x51x"), expect(b"\x83\x51x", Some((0, 2))));
    assert_eq!(of(b"end&"), expect(b"end", None));
}
