//! GetIconInfo の面の写し方。

use super::{Colors, Planes, copied, expanded, planes_of};
use crate::cases::User32Case;
use sake_gdi32::packed::Pixels;
use sake_gdi32::surface::Rgb;
use crate::User;
use crate::cursor::{ARROW, Cursor, Hcursor, IconSize, Xor};

const W: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
const B: Rgb = Rgb { red: 0, green: 0, blue: 0 };

fn cursor(and: Vec<u8>, xor: Xor) -> Cursor {
    Cursor { hot: (1, 2), size: (3, 1), and, xor, odd: false }
}

#[test]
fn planes_expand_from_the_top_bit() {
    // 幅 9 は 1 行 2 バイト。二行目は面に無いので黒。
    assert_eq!(expanded(&[0b1010_0000, 0b1000_0000], (9, 2)), [[W, B, W, B, B, B, B, B, W], [B; 9]].concat());
}

#[test]
fn a_mono_cursor_stacks_its_planes() {
    let mono = planes_of(&cursor(vec![0b1100_0000, 0], Xor::Mono(vec![0b0110_0000, 0])));
    assert_eq!(mono, Planes { icon: false, hot: (1, 2), size: (3, 1), tall: 2, mask: vec![W, W, B, B, W, W], colors: Colors::None });
    let colored = planes_of(&cursor(vec![0b1100_0000, 0], Xor::Color(vec![0x0001_0203, 0x00FF_FFFF, 0])));
    assert_eq!(colored.mask, [W, W, B]);
    assert_eq!(colored.colors, Colors::Drawn(Pixels { colors: vec![Rgb { red: 1, green: 2, blue: 3 }, W, B], spare: None }));
    let solid = planes_of(&cursor(vec![0b0100_0000, 0], Xor::Solid(vec![0xFF01_0203, 0, 0x80FF_FFFF])));
    assert_eq!(solid.colors, Colors::Drawn(Pixels { colors: vec![Rgb { red: 1, green: 2, blue: 3 }, B, W], spare: Some(vec![0xFF, 0, 0x80]) }));
}

#[test]
fn an_odd_mask_keeps_its_last_row() {
    let odd = planes_of(&Cursor { odd: true, ..cursor(vec![0b1100_0000, 0], Xor::Mono(vec![0b0110_0000, 0, 0b0010_0000, 0])) });
    assert_eq!((odd.size, odd.tall, odd.mask), ((3, 1), 3, vec![W, W, B, B, W, W, B, B, W]));
}

#[test]
fn undrawn_pictures_are_refused() {
    let mut user = User::new(sake::run::Screen::Xga);
    let icon = user.cursors.insert_icon(0x0040_0000, sake::pe::Key::Id(1), IconSize::Default).unwrap();
    let extracted = user.cursors.create_icon(crate::picture::Picture::Folder).unwrap();
    for handle in [ARROW, Hcursor(super::super::icons::system_cursor(32513)), icon, extracted] {
        assert_eq!(copied(&user, handle), Err(User32Case::SystemCursorPlanes), "{handle:?}");
    }
    let made = user.cursors.insert(cursor(vec![0, 0], Xor::Mono(vec![0, 0]))).unwrap();
    assert!(copied(&user, made).unwrap().is_some());
    user.cursors.doomed.insert(made);
    assert_eq!(copied(&user, made), Err(User32Case::UncreatedOrDyingCursor));
    assert_eq!(copied(&user, Hcursor(0)), Ok(None));
}
