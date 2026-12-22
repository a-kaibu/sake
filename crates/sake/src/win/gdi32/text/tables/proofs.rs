//! フォントの表の長さの規則の証明。

use super::{end_name, glyph_set, roomless, share, signature, told_glyph};
use crate::win::gdi32::text::ttf::Reader;

/// 任意の長さと位置で、答えた数は表の中に収まり、出力先があれば頼んだ大きさも超えず、終わりを過ぎた位置だけが失敗になること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_data_share() {
    let (len, offset, size, whole): (usize, usize, usize, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    match share(len, offset, size, whole) {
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
    let Some([size, flags, glyphs, count]) = glyph_set(&runs[..len]) else { panic!("収まる範囲を断った") };
    let mut sum = 0;
    if len > 0 {
        sum += u32::from(runs[0].1);
    }
    if len > 1 {
        sum += u32::from(runs[1].1);
    }
    assert!(size as usize == 16 + len * 4 && flags == 0 && glyphs == sum && count as usize == len);
}

/// 任意の番号と旗で、印の旗のあるときの無い字だけが 0xFFFF、他は番号のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_told_glyph() {
    let (glyph, flags): (u16, u32) = kani::any();
    assert_eq!(told_glyph(glyph, flags), if glyph == 0 && flags & 1 == 1 { 0xFFFF } else { glyph });
}

/// 任意の数と番地で、出力先があって 0 個のときだけ断る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_kerning_room() {
    let (count, out): (u32, u32) = kani::any();
    assert_eq!(roomless(count, out), count == 0 && out != 0);
}

/// 任意の 90 バイトまでの OS/2 の表で、版 0 と短い表だけを断り、語は仕様の位置の big endian の値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_signature() {
    let bytes: [u8; 90] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let told = signature(&Reader { bytes: &bytes[..len] });
    let versioned = bytes[0] != 0 || bytes[1] != 0;
    let Some(words) = told else {
        assert!(len < 86 || !versioned);
        return;
    };
    assert!(len >= 86 && versioned);
    let at: usize = kani::any();
    kani::assume(at < 6);
    let from = [42, 46, 50, 54, 78, 82][at];
    assert_eq!(words[at], u32::from_be_bytes([bytes[from], bytes[from + 1], bytes[from + 2], bytes[from + 3]]));
}

/// 任意の 3 単位の名前と置ける数で、残るのは数より 1 少ない単位までで、最後は NUL。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_face_name_ended() {
    let units: [u16; 3] = kani::any();
    let room: Option<usize> = kani::any();
    let mut name = Vec::with_capacity(4);
    for unit in units {
        name.push(unit);
    }
    end_name(&mut name, room);
    let kept = room.map_or(3, |room| room.saturating_sub(1).min(3));
    assert!(name.len() == kept + 1 && name[kept] == 0);
    let at: usize = kani::any();
    kani::assume(at < kept);
    assert_eq!(name[at], units[at]);
}
