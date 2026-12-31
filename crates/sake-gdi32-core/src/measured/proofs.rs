//! 測ったフォントの引き方の証明。Windows 実機との照合は guest/dxfont.c の縦断試験。

use super::MeasuredFont;

/// 測った論理フォントは、七語のどれか一つか、名前の長さか一字が違えば当たらない。
#[kani::proof]
#[kani::unwind(30)]
fn gdi_measured_font_row() {
    let row = MeasuredFont { header: kani::any(), face: b"Ari", language: 0, wide: [0; 15], tail: [0; 9], properties: [0; 3] };
    let header: [u32; 7] = kani::any();
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let [a, b, c, d, e, f, g] = header;
    let [p, q, r, s, t, u, v] = row.header;
    let same = a == p && b == q && c == r && d == s && e == t && f == u && g == v;
    assert_eq!(row.is(&header, &name[..len]), same && len == 3 && name[0] == b'A' && name[1] == b'r' && name[2] == b'i');
}
