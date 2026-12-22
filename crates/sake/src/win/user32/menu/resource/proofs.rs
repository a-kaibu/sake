//! メニューの雛形の版と項目の見出しの読み方の性質。Windows 実機との照合は guest/menuload.c・menuodd.c の縦断試験。

use super::{Form, extended_header, old_header};

/// 版は 0 と 1 だけ。見出しは知らないビットを拒み、受けたものは欄のビットのまま (0x0004 は右寄せの 0x4000 になる): 古い形は一つの旗から、拡張の形は三つの欄から。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn menu_template_words() {
    let version: u16 = kani::any();
    assert_eq!(Form::of(version), match version {
        0 => Some(Form::Old),
        1 => Some(Form::Extended),
        _ => None,
    });
    let (flags, state, info): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    if let Some(header) = old_header(flags) {
        let right = if flags & 4 != 0 { flags & !4 | 0x4000 } else { flags };
        let known = header.kind.bits() | header.state.bits() | if header.popup { 0x10 } else { 0 } | if header.last { 0x80 } else { 0 };
        assert_eq!(known, right);
    }
    if let Some(header) = extended_header(flags, state, info) {
        assert_eq!((header.kind.bits(), header.state.bits()), (if flags & 4 != 0 { flags & !4 | 0x4000 } else { flags }, state));
        assert_eq!(u32::from(header.popup) | u32::from(header.last) << 7, info);
    }
}
