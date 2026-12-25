//! 機械に無い書体の名前の代わりの面。
//!
//! 日本語の Windows 実機 (guest/facefall.ja-golden) は、機械に無い名前と空の名前に 日本語の文字集合 (SHIFTJIS_CHARSET、guest/fontsubst.ja-golden は
//! DEFAULT_CHARSET も) を頼むと、
//! lfPitchAndFamily だけで代わりの面を選ぶ: 等幅 (FIXED_PITCH) か、幅を決めない FF_MODERN を頼めば ＭＳ ゴシック、FF_ROMAN なら
//! ＭＳ Ｐ明朝、他は ＭＳ Ｐゴシック。高さと行の高さは面を変えない。
//!
//! 機械に有る名前は、書体の家族の全ての言語の綴りと置き換えの表 (guest/fontnames.932.txt) と、測った列挙の書体
//! ([`super::fontlist::lists`]、綴りの一つしか無いビットマップの書体を含む) で決める。機械に有るのにファイルを受け取っていない書体は
//! 代わりの面にしない (名前に結ばないまま、寸法を尋ねれば拒む)。

use crate::win::kernel32::ctype::upper;

include!(concat!(env!("OUT_DIR"), "/fontnames_table.rs"));

/// 代わりの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StandIn {
    /// ＭＳ Ｐゴシック。
    Proportional,
    /// ＭＳ ゴシック。
    Fixed,
}

impl StandIn {
    /// 面の英語の名前 (LCMAP_UPPERCASE の写し)。
    ///
    /// # 契約
    /// - 後: ＭＳ Ｐゴシック か ＭＳ ゴシック の英語の名前 @test(a_name_missing_on_the_japanese_machine_stands_on_gothic)
    ///
    /// 篩型で絞らない: 二つの面を写すだけ
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(super) const fn name(self) -> &'static str {
        match self {
            StandIn::Proportional => "MS PGOTHIC",
            StandIn::Fixed => "MS GOTHIC",
        }
    }
}

/// 機械に無い名前に日本語の文字集合と lfPitchAndFamily `pitch_and_family` を頼んだときの代わりの面。
///
/// # 契約
/// - 拒む: 測っていない lfPitchAndFamily は `None`
/// - 後: 等幅 (1) か、幅を決めない (0) FF_MODERN なら ＭＳ ゴシック、FF_ROMAN でない他の家族の 0 と、可変 (2) なら ＭＳ Ｐゴシック @kani(gdi_font_stand_in) @test(sake::guests facefall_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(u8) -> Option<StandIn>)]
pub(super) const fn stand_in(pitch_and_family: u8) -> Option<StandIn> {
    match pitch_and_family {
        0x00 | 0x02 | 0x20 | 0x22 | 0x32 | 0x40 | 0x42 | 0x50 | 0x52 => Some(StandIn::Proportional),
        0x01 | 0x21 | 0x30 | 0x31 | 0x41 | 0x51 => Some(StandIn::Fixed),
        _ => None,
    }
}

/// 日本語の Windows の機械に有る名前か (LCMAP_UPPERCASE の写しの UTF-16、NUL を含まない)。
///
/// # 契約
/// - 後: 縦書きの書体の `@` を除いた名前が、書体の家族の綴り・置き換えの名前・列挙した書体のどれかと
///   LCMAP_UPPERCASE の写しで一致すれば真 @test(names_on_the_japanese_machine_keep_their_own_face)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(super) fn installed(name: &[u16]) -> bool {
    let want = name.strip_prefix(&[u16::from(b'@')]).unwrap_or(name);
    FONT_NAMES_932.iter().any(|known| known.encode_utf16().map(upper).eq(want.iter().copied())) || super::fontlist::lists(want)
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
