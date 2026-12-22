//! DXGI_FORMAT の単位の大きさと、型の無い形ごとの仲間。
//!
//! 大きさと仲間は Direct3D 11 の仕様の表。歩幅は実機 (guest/d3d11use.golden・guest/d3d11swap.golden)。

use super::formats::support;

/// 画素 (か、圧縮した形の 4x4 の区画) の単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) struct Unit {
    /// 単位のバイト数。
    pub(in crate::win) bytes: u32,
    /// 単位の一辺の画素の数 (1 か 4)。
    pub(in crate::win) side: u32,
}

impl Unit {
    /// `texels` 画素を覆う単位の数。
    ///
    /// # 契約
    /// - 後: 切り上げた数 (一辺が 0 の単位は無いので、割る数は 1 以上) @kani(d3d11_units_cover)
    ///
    /// 篩型で絞らない: 画素の数はどの値でも (割るだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub(in crate::win) const fn covering(self, texels: u32) -> u32 {
        if self.side == 4 { texels.div_ceil(4) } else { texels }
    }
}

/// 形 `format` の単位。
///
/// # 契約
/// - 拒む: 画素の単位の無い形 (0・1 ビットの形・画素を分け合う形・動画の形) は `None`
/// - 後: 単位のバイト数と一辺 @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_family_units)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<Unit>)]
pub(in crate::win) const fn unit(format: u32) -> Option<Unit> {
    let (bytes, side) = match format {
        1..=4 => (16, 1),
        5..=8 => (12, 1),
        9..=22 => (8, 1),
        23..=47 | 67 | 87..=93 => (4, 1),
        48..=59 | 85 | 86 | 115 => (2, 1),
        60..=65 => (1, 1),
        70..=72 | 79..=81 => (8, 4),
        73..=78 | 82..=84 | 94..=99 => (16, 4),
        _ => return None,
    };
    Some(Unit { bytes, side })
}

/// 形 `format` の仲間の、型の無い形の番号。仲間の無い形は自分の番号。
///
/// # 契約
/// - 後: 型の無い形の番号 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_family_units)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(in crate::win) const fn family(format: u32) -> u32 {
    match format {
        1..=4 => 1,
        5..=8 => 5,
        9..=14 => 9,
        15..=18 => 15,
        19..=22 => 19,
        23..=25 => 23,
        27..=32 => 27,
        33..=38 => 33,
        39..=43 => 39,
        44..=47 => 44,
        48..=52 => 48,
        53..=59 => 53,
        60..=64 => 60,
        70..=72 => 70,
        73..=75 => 73,
        76..=78 => 76,
        79..=81 => 79,
        82..=84 => 82,
        87 | 90 | 91 => 90,
        88 | 92 | 93 => 92,
        94..=96 => 94,
        97..=99 => 97,
        other => other,
    }
}

/// 形 `format` が型の無い形か。
///
/// # 契約
/// - 後: 型の無い形なら真 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(in crate::win) const fn typeless(format: u32) -> bool {
    matches!(format, 1 | 5 | 9 | 15 | 19 | 23 | 27 | 33 | 39 | 44 | 48 | 53 | 60 | 70 | 73 | 76 | 79 | 82 | 90 | 92 | 94 | 97)
}

/// 形 `format` が使い道 `bits` (D3D11_FORMAT_SUPPORT) のどれかを持つか。型の無い形は、仲間のどれかが持てば持つ。
///
/// # 契約
/// - 後: 型のある形は自分の旗、型の無い形は仲間の旗を合わせた旗が `bits` と重なるか @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と旗はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub(in crate::win) fn serves(format: u32, bits: u32) -> bool {
    if typeless(format) {
        (0..0x86).any(|member| family(member) == format && support(member) & bits != 0)
    } else {
        support(format) & bits != 0
    }
}
