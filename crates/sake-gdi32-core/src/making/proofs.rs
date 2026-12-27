//! 装置のビットマップを作る関数の証明。

use super::{Extents, Row, Shape, extent, format_of, whitest, whole_rows};
use crate::mono::Cells;
use sake_geom::Size;

/// 大きさの読み方: 任意の幅と高さで、0 があれば標準のビットマップ、無くて負があれば失敗、他はその大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bitmap_size() {
    let (width, height): (i32, i32) = kani::any();
    let got = extent(Size { width: width.cast_unsigned(), height: height.cast_unsigned() });
    let expected = if width == 0 || height == 0 {
        Extents::Stock
    } else if width < 0 || height < 0 {
        Extents::Negative
    } else {
        Extents::Made(Size { width: width.cast_unsigned(), height: height.cast_unsigned() })
    };
    assert_eq!(got, expected);
}

/// 形式: 任意の planes とビット数で、作るのは 1 以下どうしの白黒と 1 と 32 の組だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bitmap_format() {
    let (planes, bits): (u32, u32) = kani::any();
    match format_of(Shape { planes, bits }) {
        Ok(Some(Cells::Mono)) => assert!(planes <= 1 && bits <= 1),
        Ok(Some(Cells::Screen)) => assert_eq!((planes, bits), (1, 32)),
        Ok(None) => assert_eq!((planes, bits), (0, 32)),
        Err(_) => assert!(planes > 1 || bits > 1 && bits != 32),
    }
}

/// BITMAP の行の幅: 任意の行の幅と幅と 32 以下のビット数で、受けた行には全ての画素が入る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bitmap_stride() {
    let (stride, width, bits): (u32, u32, u32) = kani::any();
    kani::assume(bits <= 32);
    let whole = whole_rows(Row { stride, width, bits });
    let fits = u64::from(width) * u64::from(bits) <= u64::from(stride) * 8;
    assert_eq!(whole, stride > 0 && stride % 2 == 0 && fits);
}

/// 白になる番号: 三つの任意の色で、選んだ番号より白に近い色は無く、同じ近さなら前の番号。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(cadical)]
fn gdi_mono_white() {
    let table: [[u8; 4]; 3] = kani::any();
    let found = whitest(&table);
    let far = |[blue, green, red, _]: [u8; 4]| [blue, green, red].map(|value| (255 - u32::from(value)).pow(2)).iter().sum::<u32>();
    for at in 0..3 {
        assert!(far(table[found]) <= far(table[at]));
        assert!(at >= found || far(table[at]) > far(table[found]));
    }
}

/// 上から下の DIB の見出しは、高さの符号だけを替えて真、他はそのままで偽。符号を替えられない高さと、高さに届かない見出しは拒む。長さ 13 までの全てのバイト列。
#[kani::proof]
#[kani::unwind(15)]
fn gdi_upright_header() {
    let before: [u8; 13] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= before.len());
    let answer = super::upright(before[..len].to_vec());
    let height = i32::from_le_bytes([before[8], before[9], before[10], before[11]]);
    let refused = len < 12 || height == i32::MIN;
    let Some((head, top_down)) = answer else {
        assert!(refused);
        return;
    };
    assert!(!refused && top_down == (height < 0) && head.len() == len);
    let mut want = before;
    want[8..12].copy_from_slice(&height.wrapping_abs().to_le_bytes());
    assert!(top_down && head[..] == want[..len] || !top_down && head[..] == before[..len]);
}
