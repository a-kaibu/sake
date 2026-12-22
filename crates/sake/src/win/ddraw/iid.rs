//! DirectDraw の本体の QueryInterface が答えるインターフェイスの IID。

use crate::win::ole32::com::guid;

/// IDirectDraw の IID。
pub(super) const DIRECT_DRAW: [u8; 16] = guid(0x6C14_DB80, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IDirectDraw2 の IID。
pub(super) const DIRECT_DRAW2: [u8; 16] = guid(0xB3A6_F3E0, 0x2B43, 0x11CF, [0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
/// IDirectDraw4 の IID。
pub(super) const DIRECT_DRAW4: [u8; 16] = guid(0x9C59_509A, 0x39BD, 0x11D1, [0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5]);
/// IDirectDraw7 の IID。
pub(super) const DIRECT_DRAW7: [u8; 16] = guid(0x15E6_5EC0, 0x3B9C, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B]);
/// IDirect3D7 の IID。
pub(super) const DIRECT3D7: [u8; 16] = guid(0xF504_9E77, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);

/// 本体に問い合わせたインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// IDirectDraw。
    First,
    /// IDirectDraw2。
    Second,
    /// IDirectDraw4。
    Fourth,
    /// IDirectDraw7。
    Seventh,
    /// IDirect3D7。
    Direct3d,
    /// 他の IID。
    Unknown,
}

impl Asked {
    /// 問い合わせの IID が指すインターフェイス。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 上の五つの IID ならそのインターフェイス、他の並びは [`Asked::Unknown`] @kani(ddraw_asked_interface) @test(sake::guests ddver::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 並びはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) fn of(iid: &[u8]) -> Self {
        if iid == DIRECT_DRAW {
            Self::First
        } else if iid == DIRECT_DRAW2 {
            Self::Second
        } else if iid == DIRECT_DRAW4 {
            Self::Fourth
        } else if iid == DIRECT_DRAW7 {
            Self::Seventh
        } else if iid == DIRECT3D7 {
            Self::Direct3d
        } else {
            Self::Unknown
        }
    }
}
