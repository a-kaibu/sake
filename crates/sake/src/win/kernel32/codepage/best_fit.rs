//! 1252 の、最も近い文字への置き換えを含む UTF-16 の一文字の変換 (WideCharToMultiByte の既定の動き)。
//!
//! 表は Windows 実機 (guest/bestfit.golden: UTF-16 の全ての単位) から build.rs (build/bestfit.rs) が作る。

include!(concat!(env!("OUT_DIR"), "/bestfit_table.rs"));

/// UTF-16 の一文字の、最も近い 1252 のバイト。
///
/// # 契約
/// - 拒む: 似た文字も無い文字は `None` (既定の文字 `?` になる)
/// - 後: ASCII はそのまま、他は測った表のバイト @test(sake::guests bestfit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
#[must_use]
pub(crate) fn western(unit: u16) -> Option<u8> {
    if unit < 0x80 {
        return u8::try_from(unit).ok();
    }
    WESTERN_FIT.binary_search_by_key(&unit, |(key, _)| *key).ok().and_then(|at| WESTERN_FIT.get(at)).map(|(_, byte)| *byte)
}
