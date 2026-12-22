//! GDI 実装の Kani ハーネス。API 全体でなく、対象関数と入力範囲は docs/proofs.tsv。

/// kikizake GDI.ROP3.TRUTH。任意のビット位置に他のビットが影響しないことも調べる。
#[kani::proof]
#[kani::unwind(10)]
fn gdi_rop3_bit() {
    let code: u8 = kani::any();
    let (p, s, d): (u32, u32, u32) = kani::any();
    let i = kani::any::<u32>() & 31;
    let bit = |v: u32| (v >> i) & 1;
    let index = (bit(p) << 2) | (bit(s) << 1) | bit(d);
    assert_eq!(bit(super::surface::rop3(code, p, s, d)), u32::from(code >> index) & 1);
}

/// kikizake GDI.ROP2.TRUTH と GDI.ROP2.ZERO。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_rop2_bit() {
    let mode: u32 = kani::any();
    kani::assume(mode <= 16);
    let (p, d): (u32, u32) = kani::any();
    let i = kani::any::<u32>() & 31;
    let bit = |v: u32| (v >> i) & 1;
    let index = (bit(p) << 1) | bit(d);
    assert_eq!(bit(super::draw::rop2(mode, p, d)), (mode.wrapping_sub(1) >> index) & 1);
}

/// GDI.RGN.RECT。端点の小さい方だけを含むという仕様を、方向別に書く。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_rect_membership() {
    let [l, t, r, b, x, y]: [i32; 6] = kani::any();
    let rect = super::regions::ordered_box([l, t, r, b]);
    let horizontal = (l <= x && x < r) || (r <= x && x < l);
    let vertical = (t <= y && y < b) || (b <= y && y < t);
    assert_eq!(rect.contains(i64::from(x), i64::from(y)), horizontal && vertical);
    assert_eq!(rect.is_empty(), l == r || t == b);
}

/// 有効な深さの必要十分条件を、符号つきの広い整数で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_restore_index() {
    let depth: usize = kani::any();
    let level: i32 = kani::any();
    let n = i128::from(level);
    let len = i128::try_from(depth).unwrap();
    let wanted = if n > 0 { n - 1 } else { len + n };
    let index = super::dc::restore_index(depth, level);
    assert_eq!(index.is_some(), wanted >= 0 && wanted < len);
    if let Some(i) = index {
        assert_eq!(i128::try_from(i).unwrap(), wanted);
    }
}

/// CreateBitmap・SetBitmapBits の白黒の行の幅: 偶数バイトで、幅のビットを収める最小の 16 ビットの倍数。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_mono_stride() {
    let width: u32 = kani::any();
    kani::assume(width <= u32::MAX - 15);
    let stride = u64::from(super::device::mono_stride(width));
    let bits = u64::from(width);
    assert_eq!(stride % 2, 0);
    assert!(stride * 8 >= bits);
    assert!(stride * 8 < bits + 16);
}

/// TextOutA の長さの道: 負の長さ・既定のフォントの長さ 0・それ以外を、全ての u32 の長さで分ける。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_length() {
    use super::text::draw::{TextLength, text_length};
    let len: u32 = kani::any();
    let stock: bool = kani::any();
    let wanted = if len > 0x7FFF_FFFF {
        TextLength::Negative
    } else if len == 0 && stock {
        TextLength::Skip
    } else {
        TextLength::Draw
    };
    assert_eq!(text_length(len, stock), wanted);
}

/// GetTextFaceA のメモリのフォントの名前: NUL の前の ASCII の字はそのまま 1 バイトになり、ASCII でない字があれば拒む。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_face_ascii() {
    let units: [u16; 3] = kani::any();
    let got = super::text::ascii_face(&units);
    let end = if units[0] == 0 { 0 } else if units[1] == 0 { 1 } else if units[2] == 0 { 2 } else { 3 };
    let ascii = (0..end).all(|at| units[at] < 0x80);
    match got {
        Some(bytes) => {
            assert!(ascii);
            assert_eq!(bytes.len(), end);
            for at in 0..end {
                assert_eq!(u16::from(bytes[at]), units[at]);
            }
        }
        None => assert!(!ascii),
    }
}

/// GetObjectA の消したフォント: DC に選んだままなら拒み、他は 0。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_deleted_font_object() {
    let selected: bool = kani::any();
    assert_eq!(super::object::deleted_font(selected), if selected { Err(crate::win::cases::Gdi32Case::DeletedFont) } else { Ok(0) });
}

/// SetMapMode の形: MM_TEXT は通し、0 と 9 以上は範囲の外、2 から 8 は拒む。任意の形。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_map_mode_step() {
    use super::attrs::{MapStep, map_mode_step};
    let mode: u32 = kani::any();
    let expected = match mode {
        1 => Ok(MapStep::Text),
        2..=8 => Err(crate::win::cases::Gdi32Case::MapModeUnmeasured),
        _ => Ok(MapStep::OutOfRange),
    };
    assert_eq!(map_mode_step(mode), expected);
}

/// CreateDIBSection の使い方: 0 は RGB、1 はパレットの番号、他は範囲の外。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dib_usage() {
    use super::api::{DibUsage, dib_usage};
    let usage: u32 = kani::any();
    let expected = match usage {
        0 => DibUsage::Rgb,
        1 => DibUsage::Palette,
        _ => DibUsage::Invalid,
    };
    assert_eq!(dib_usage(usage), expected);
}

/// SelectObject は、エラーを書くのはフォントを NULL の DC に選ぶときと消した DC だけで、NULL のオブジェクトを選ぶことはない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_select_choice() {
    use super::api::{Choice, choice};
    use crate::win::error::WinError;
    let (dc, dead, object, font): (u32, bool, u32, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    match choice(dc, dead, object, font) {
        Choice::Fail(WinError::INVALID_HANDLE) => assert!(dc == 0 && font),
        Choice::Fail(error) => assert!(dead && error == WinError::INVALID_PARAMETER),
        Choice::Nothing => assert!(object == 0 && !dead),
        Choice::Select => assert!(object != 0 && !dead && !(dc == 0 && font)),
    }
}

/// 画素の無い DIB は、幅が正でないか高さが 0 のもので、他は幅も行の数も 1 以上。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dib_without_pixels() {
    use super::api::no_pixels;
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    let pixels = i64::from(width).max(0) * i64::from(height).abs();
    assert_eq!(no_pixels(width, height), pixels == 0);
}

/// DIBSECTION の残り: 色表のあるビット数は拒み、他は大きさ 40・正の高さ・行の幅と高さの積・解像度と色の数 0・section NULL。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dib_section_rest() {
    use super::surface::Depth;
    let pick: u8 = kani::any();
    let depth = match pick % 7 {
        0 => Depth::Indexed1,
        1 => Depth::Indexed4,
        2 => Depth::Indexed8,
        3 => Depth::Rgb555,
        4 => Depth::Rgb565,
        5 => Depth::Rgb24,
        _ => Depth::Rgb32,
    };
    let width: u32 = kani::any();
    let height: u32 = kani::any();
    let stride: u32 = kani::any();
    match super::object::dib_section_rest(depth, width, height, stride) {
        None => assert!(matches!(depth, Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8)),
        Some(rest) => {
            assert!(!matches!(depth, Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8));
            assert!(rest[0] == 40 && rest[1] == width && rest[2] == height);
            assert_eq!(rest[3], u32::from(depth.bits()) << 16 | 1);
            assert_eq!(rest[5], stride.wrapping_mul(height));
            assert!(rest[6] == 0 && rest[7] == 0 && rest[8] == 0 && rest[9] == 0 && rest[13] == 0 && rest[14] == 0);
            assert_eq!(rest[4] == 3, matches!(depth, Depth::Rgb555 | Depth::Rgb565));
        }
    }
}

/// 中間調のパレットの表: 256 項目で、0 から 9 と 246 から 255 は旗 0、他は旗 PC_NOCOLLAPSE (4)。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_halftone_flags() {
    let index: usize = kani::any();
    kani::assume(index < 256);
    let entries = &super::palette::HALFTONE_ENTRIES;
    assert_eq!(entries.len(), 256);
    let flags = entries[index] >> 24;
    assert_eq!(flags, if index < 10 || index >= 246 { 0 } else { 4 });
}

/// 書体の列挙の名前の照合: 両方 NULL、または ASCII の大文字と小文字を除いて同じ 2 バイトまでの名前だけが合う。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_font_name_matches() {
    use crate::win::gdi32::text::fontlist::name_matches;
    let known: [u8; 2] = kani::any();
    let asked: [u8; 2] = kani::any();
    let known_len: usize = kani::any();
    let asked_len: usize = kani::any();
    kani::assume(known_len <= 2 && asked_len <= 2);
    let known = &known[..known_len];
    let asked = &asked[..asked_len];
    let fold = |byte: u8| if byte.is_ascii_uppercase() { byte + 32 } else { byte };
    let same = known_len == asked_len && known.iter().zip(asked).all(|(a, b)| fold(*a) == fold(*b));
    assert_eq!(name_matches(Some(known), Some(asked)), same);
    assert!(name_matches(None, None));
    assert!(!name_matches(None, Some(asked)));
    assert!(!name_matches(Some(known), None));
}

/// COLORREF の印の意味は、値の全てで測った規則のとおり。色から作った COLORREF はその色のまま戻る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_colorref_kinds() {
    use super::colorref::{ColorRef, Kind};
    let word: u32 = kani::any();
    let color = ColorRef(word);
    assert!(color.word() == word);
    let index = word & 0xFFFF;
    match color.kind() {
        Ok(Kind::Table(got)) => assert!(word >> 16 == 0x10FF && u32::from(got) == index),
        Ok(Kind::Palette(got)) => assert!(matches!(word >> 24, 1 | 3) && u32::from(got) == index),
        Ok(Kind::Rgb(rgb)) => assert!(word >> 24 & 1 == 0 && word >> 16 != 0x10FF && ColorRef::of(rgb).word() == word & 0x00FF_FFFF),
        Err(_) => assert!(word >> 24 & 1 == 1 && !matches!(word >> 24, 1 | 3)),
    }
}

/// 上から下の DIB の見出しは、高さの符号だけを替えて真、他はそのままで偽。符号を替えられない高さと、高さに届かない見出しは拒む。長さ 13 までの全てのバイト列。
#[kani::proof]
#[kani::unwind(15)]
fn gdi_upright_header() {
    let before: [u8; 13] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= before.len());
    let answer = super::device::create::upright(before[..len].to_vec());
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

/// 任意の始まりと数と色表の長さで、色表の中に収まる範囲だけを答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_color_entries() {
    let (start, count, len): (usize, usize, usize) = (kani::any(), kani::any(), kani::any());
    match super::api::entries_of(start, count, len) {
        Some((first, end)) => assert!(first == start && end - first == count && end <= len),
        None => assert!(start > len || count > len - start),
    }
}

/// 矩形から矩形を除いた残りの四つは、前の点のうち除いた矩形に無い点をちょうど一度ずつ含む。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_region_remove() {
    let area = |[left, top, right, bottom]: [i32; 4]| super::surface::Area { left: left.into(), top: top.into(), right: right.into(), bottom: bottom.into() };
    let (whole, cut) = (area(kani::any()), area(kani::any()));
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let (x, y) = (i64::from(x), i64::from(y));
    let [above, below, left, right] = whole.pieces(cut).map(|piece| u32::from(piece.contains(x, y)));
    assert_eq!(above + below + left + right, u32::from(whole.contains(x, y) && !cut.contains(x, y)));
}

/// ハンドルから読む種類は、登録のときに番号へ入れた種類で、違う登録の番号は種類によらず重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_handle_families() {
    use super::{FIRST_HANDLE, family::{Family, HANDLE_STEP}};
    let any = || match kani::any::<u8>() % 6 {
        0 => Family::Dc,
        1 => Family::Bitmap,
        2 => Family::Brush,
        3 => Family::Palette,
        4 => Family::Region,
        _ => Family::Other,
    };
    let (left, right) = (any(), any());
    let (first, second): (u16, u16) = (kani::any(), kani::any());
    let handle = |at: u16, family: Family| super::Hgdi(FIRST_HANDLE + u32::from(at) * HANDLE_STEP + family.bits());
    assert_eq!(Family::from_handle(handle(first, left)), Some(left));
    assert_eq!(handle(first, left) == handle(second, right), first == second && left == right);
    let word: u32 = kani::any();
    if let Some(family) = Family::from_handle(super::Hgdi(word)) {
        assert_eq!(word % HANDLE_STEP, family.bits());
    }
}

/// システムの色のブラシのハンドルは、番号ごとに違い、標準のオブジェクトの範囲の中にある。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_brush_handles() {
    use super::{FIRST_HANDLE, STOCK_BASE, SYSTEM_BRUSH_BASE, system_brush_handle};
    let (left, right): (u8, u8) = (kani::any(), kani::any());
    let handle = system_brush_handle(left).0;
    assert!(handle >= SYSTEM_BRUSH_BASE && handle < FIRST_HANDLE && SYSTEM_BRUSH_BASE > STOCK_BASE);
    assert_eq!(handle == system_brush_handle(right).0, left == right);
}

/// 枠の四つの辺は、幅と高さが 2 以上の矩形で、枠の点をちょうど一度ずつ持つ。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_look_edges_do_not_overlap() {
    let (left, top, width, height): (i32, i32, i32, i32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    kani::assume(width >= 2 && height >= 2);
    let (left, top, x, y) = (i64::from(left), i64::from(top), i64::from(x), i64::from(y));
    let (right, bottom) = (left + i64::from(width), top + i64::from(height));
    let edges = super::look::edges(super::surface::Area { left, top, right, bottom });
    let mut holding = 0;
    for edge in edges {
        if x >= edge.left && x < edge.right && y >= edge.top && y < edge.bottom {
            holding += 1;
        }
    }
    let inside = x >= left && x < right && y >= top && y < bottom;
    let border = inside && (x == left || x == right - 1 || y == top || y == bottom - 1);
    assert_eq!(holding, u32::from(border));
}

/// GdiAlphaBlend の画素: 任意の転送元・転送先・定数で、定数だけの混ぜ方は重みつきの和の最も近い整数、AC_SRC_ALPHA は縮めたアルファが
/// 0 なら書かない (実機 guest/gditrans.golden の規則を 32 ビットの式で書く)。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_blended_pixel() {
    use super::blend::{Alpha, blended};
    let (source, dest): (u8, u8) = kani::any();
    let (alpha, constant): (u8, u8) = kani::any();
    let near = |sum: u32| (sum + 127) / 255;
    let (s, d, a, c) = (u32::from(source), u32::from(dest), u32::from(alpha), u32::from(constant));
    let flat = blended([source, 0, 255, alpha], [dest; 4], constant, Alpha::Constant);
    assert_eq!(flat.map(|pixel| u32::from(pixel[0])), Some(near(s * c + d * (255 - c))));
    let shrunk = near(a * c);
    let mixed = blended([source, 0, 255, alpha], [dest; 4], constant, Alpha::PerPixel);
    assert_eq!(mixed.is_none(), shrunk == 0);
    if let Some(pixel) = mixed {
        let rest = near(d * (255 - shrunk));
        assert_eq!(u32::from(pixel[0]), (near(s * c) + rest) % 256);
        assert_eq!(u32::from(pixel[3]), (shrunk + rest) % 256);
    }
}

/// GdiTransparentBlt のキー: 任意の画素 (青・緑・赤) と COLORREF で、COLORREF の下の 24 ビット (赤が下) が一致するときだけ写さない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_transparent_key() {
    let pixel: [u8; 3] = kani::any();
    let key: u32 = kani::any();
    let [blue, green, red] = pixel;
    let colour = u32::from(blue) << 16 | u32::from(green) << 8 | u32::from(red);
    assert_eq!(super::blend::is_key(pixel, key), colour == key & 0xFF_FFFF);
}

/// GetTextExtentExPointA の収まる文字の数: 任意の 3 つの累積の幅と最大の幅で、答えの前は全て収まり、答えの所は収まらない。負の最大の幅は 0。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_fitted_count() {
    let widths: [i64; 3] = kani::any();
    let most: u32 = kani::any();
    let count = super::text::metrics::fitted(&widths, most);
    let fits = |index: usize| most <= 0x7FFF_FFFF && widths[index] <= i64::from(most);
    assert!(count <= 3);
    for index in 0..3 {
        if (index as u32) < count {
            assert!(fits(index));
        }
    }
    if count < 3 {
        assert!(!fits(count as usize));
    }
}
