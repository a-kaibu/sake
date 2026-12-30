//! フォントの表の長さの規則の証明。

use super::{Part, glyph_set, share};

/// 任意の長さと位置で、答えた数は表の中に収まり、出力先があれば頼んだ大きさも超えず、終わりを過ぎた位置だけが失敗になること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_data_share() {
    let (len, offset, size, whole): (usize, usize, usize, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    match share(Part { len, offset, size }, whole) {
        Some(count) => {
            assert!(offset <= len && count <= len - offset);
            assert!(!whole || count == len - offset);
            assert!(whole || count == size || count == len - offset && count < size);
        }
        None => assert!(offset > len),
    }
}

/// GLYPHSET の前の 4 語: 任意の 2 つの範囲で、長さは 16 バイトと範囲ごとに 4 バイト、字の数は和。
#[kani::proof]
#[kani::unwind(3)]
fn gdi_glyph_set() {
    let runs: [(u16, u16); 2] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 2);
    let Some([size, flags, glyphs, count]) = glyph_set(runs[..len].iter().map(|run| run.1)) else { panic!("収まる範囲を断った") };
    let mut sum = 0;
    if len > 0 {
        sum += u32::from(runs[0].1);
    }
    if len > 1 {
        sum += u32::from(runs[1].1);
    }
    assert!(size as usize == 16 + len * 4 && flags == 0 && glyphs == sum && count as usize == len);
}
