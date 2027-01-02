//! .cur と .ico のファイルの中身から作るカーソルの画素。Windows 実機との照合は guest/curfile.c (画素は GetIconInfo を
//! 持たない sake では見えないので、ここで確かめる)。

use proptest::prelude::*;

use super::parse;
use crate::cases::User32Case;
use crate::cursors::Xor;

/// 項目の像の位置 (ICONDIR と一つの ICONDIRENTRY の後)。
const IMAGE: u32 = 22;

/// 色表の `index` 番の BGR と予約。
const fn quad(index: u8) -> [u8; 4] {
    [index, 0x40 | index, 0x80 | index, 0]
}

/// 上から `y` 行、左から `x` 桁の画素の色の番号 (行と桁を入れ替えても、逆さにしても違う模様になる)。
fn pixel(x: u32, y: u32) -> u8 {
    u8::try_from((x ^ y.rotate_left(1)) & 15).unwrap()
}

/// 種類 `kind`、熱点 (3, 5) の、32x32 の 16 色の像が一つのファイル。画素は [`pixel`]、AND の面は [`mask_row`]。
fn sixteen_colors(kind: u16) -> Vec<u8> {
    let mut dib = Vec::new();
    for field in [40u32, 32, 64, 1 | 4 << 16, 0, 0, 0, 0, 0, 0] {
        dib.extend(field.to_le_bytes());
    }
    for index in 0..16 {
        dib.extend(quad(index));
    }
    for y in (0..32u32).rev() {
        for x in (0..32u32).step_by(2) {
            dib.push(pixel(x, y).wrapping_shl(4) | pixel(x | 1, y));
        }
    }
    for y in (0..32u32).rev() {
        dib.extend(mask_row(y));
    }
    let mut file = Vec::new();
    for field in [0, kind, 1] {
        file.extend(field.to_le_bytes());
    }
    file.extend([32, 32, 16, 0]);
    file.extend([3u16, 5].into_iter().flat_map(u16::to_le_bytes));
    file.extend(u32::try_from(dib.len()).unwrap().to_le_bytes());
    file.extend(IMAGE.to_le_bytes());
    file.extend(dib);
    file
}

/// 上から `y` 行の AND の面の 4 バイト。
fn mask_row(y: u32) -> [u8; 4] {
    (0..32u32).filter(|x| (x ^ y.rotate_left(2)) & 7 < 3).fold(0u32, |row, x| row | 0x8000_0000u32.wrapping_shr(x)).to_be_bytes()
}

/// 16 色の像は、上の行から色表の色と AND の面になる。熱点はカーソルなら項目の欄、アイコンなら中央。
#[test]
fn sixteen_color_cursor_files_keep_their_pixels() {
    for (kind, x, y) in [(2, 3, 5), (1, 16, 16)] {
        let cursor = parse(&sixteen_colors(kind)).unwrap().unwrap();
        assert_eq!((cursor.hot, cursor.size), (sake_geom::Point { x, y }, sake_geom::Size { width: 32, height: 32 }));
        let expected: Vec<u32> = (0..32u32)
            .flat_map(|y| (0..32u32).map(move |x| pixel(x, y)))
            .map(|index| {
                let [blue, green, red, _] = quad(index);
                u32::from_be_bytes([0, red, green, blue])
            })
            .collect();
        assert_eq!(cursor.xor, Xor::Color(expected));
        assert_eq!(cursor.and, (0..32).flat_map(mask_row).collect::<Vec<u8>>());
    }
}

/// 色の数の欄が全ての色の数でも 0 と同じカーソルで、足りない数の色表は扱わない。
#[test]
fn a_full_color_count_means_the_same_as_zero() {
    let plain = sixteen_colors(2);
    // 項目の像の位置から、BITMAPINFOHEADER の biClrUsed まで。
    let with_used = |used: u8| {
        let mut file = plain.clone();
        *file.get_mut(usize::try_from(IMAGE).unwrap().checked_add(32).unwrap()).unwrap() = used;
        parse(&file)
    };
    assert_eq!(with_used(16).unwrap(), parse(&plain).unwrap());
    assert_eq!(with_used(15), Err(User32Case::CursorImageForm));
}

/// どの長さで切っても、NULL になるか扱わない使い方になり、カーソルにはならない。
#[test]
fn cut_cursor_files_make_no_cursor() {
    let file = sixteen_colors(2);
    for len in 0..file.len() {
        assert!(matches!(parse(file.get(..len).unwrap()), Ok(None) | Err(User32Case::ShortCursorImage)), "{len}");
    }
}

proptest! {
    /// どんな中身も、形か `None` か扱わない使い方のどれかになる。ファイルの見出しより短いか初めの語が 0 でなければ `None`。
    #[test]
    fn any_file_is_read_or_refused(file in proptest::collection::vec(any::<u8>(), 0..64)) {
        let read = parse(&file);
        if !file.starts_with(b"RIFF") && (file.len() < 22 || file.first_chunk::<2>() != Some(&[0, 0])) {
            prop_assert_eq!(read, Ok(None));
        }
    }
}
