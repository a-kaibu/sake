//! コードページ 932 (Windows の Shift_JIS) と UTF-16 の変換。
//!
//! 表は Windows 実機の出力 (guest/cp932.golden) から build.rs が作る (crates/sake/build/cp932.rs)。
//! 変換できない列の扱い (フラグ無しで何に置き換え、どこから読み直すか) も表が持ち、ここは表を
//! 引いて列を進めるだけである。

/// 1 バイトの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Single {
    /// 一文字。
    Char(u16),
    /// 2 バイトの文字の先頭。
    Lead(&'static Lead),
    /// 変換できない (フラグ無しのときの置き換え)。
    Invalid(u16),
}

/// 変換できない組のフラグ無しの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Loose {
    /// 2 バイトを一文字に置き換える。
    Both(u16),
    /// 先頭のバイトだけを一文字に置き換え、続きのバイトから読み直す。
    LeadOnly(u16),
}

/// 先頭のバイトに続くバイトの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pair {
    /// 一文字。
    Char(u16),
    /// 変換できない。
    Invalid(Loose),
}

/// 一つの先頭のバイトの表。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Lead {
    /// 先頭のバイトだけで終わる列の、フラグ無しの置き換え。
    pub(super) alone: u16,
    /// 続きのバイト 00..FF の読み方。
    pub(super) pairs: [Pair; 256],
}

/// UTF-16 の一文字を 932 にした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// 1 バイト。
    One(u8),
    /// 2 バイト。
    Two(u8, u8),
    /// 変換できず、既定の文字に置き換える。
    Default,
}

include!(concat!(env!("OUT_DIR"), "/cp932_table.rs"));

/// 変換できない列があったときの扱い (`MB_ERR_INVALID_CHARS` の有無)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    /// 置き換えて続ける (フラグ無し)。
    Replace,
    /// 失敗する (`MB_ERR_INVALID_CHARS`)。
    Fail,
}

/// 変換できない列で失敗した。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Untranslatable;

/// 932 のバイト列を UTF-16 にする。
///
/// # 契約
/// - 拒む: `invalid` が `Fail` で変換できない列があれば `Untranslatable` @test(any_bytes_decode_and_strict_agrees_when_it_succeeds)
/// - 後: 一文字ずつ `decode_one` で読んだ UTF-16 の列。`Replace` なら必ず成功する @test(any_bytes_decode_and_strict_agrees_when_it_succeeds)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Invalid) -> Result<Vec<u16>, Untranslatable>)]
pub fn decode(bytes: &[u8], invalid: Invalid) -> Result<Vec<u16>, Untranslatable> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    // 残りの切れ端の型紙 (`[first, tail @ ..]`) は Flux が扱えないので、`split_first` で分ける。
    while let Some((first, tail)) = rest.split_first() {
        let (unit, next) = decode_one(*first, tail, invalid)?;
        out.push(unit);
        rest = next;
    }
    Ok(out)
}

/// `first` から始まる列 (続きは `tail`) の最初の一文字と、残りの列。
///
/// # 契約
/// - 拒む: `invalid` が `Fail` で、最初の文字が変換できない列なら `Untranslatable` @test(decoding_agrees_with_whatwg_except_for_the_replacement)
/// - 後: Windows 実機の表で読んだ最初の一文字と、その後の残りの列 (変換できない組は表の置き換えと読み直しの位置に従う) @test(decoding_agrees_with_whatwg_except_for_the_replacement)
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8, &[u8], Invalid) -> Result<(u16, &[u8]), Untranslatable>)]
pub fn decode_one(first: u8, tail: &[u8], invalid: Invalid) -> Result<(u16, &[u8]), Untranslatable> {
    let replace = |unit: u16| if invalid == Invalid::Replace { Ok(unit) } else { Err(Untranslatable) };
    Ok(match at(&SINGLE, first) {
        Single::Char(unit) => (unit, tail),
        Single::Invalid(unit) => (replace(unit)?, tail),
        Single::Lead(lead) => match tail.split_first() {
            None => (replace(lead.alone)?, tail),
            Some((trail, after)) => match at(&lead.pairs, *trail) {
                Pair::Char(unit) => (unit, after),
                Pair::Invalid(Loose::Both(unit)) => (replace(unit)?, after),
                Pair::Invalid(Loose::LeadOnly(unit)) => (replace(unit)?, tail),
            },
        },
    })
}

/// MB_COMPOSITE が `unit` を分ける二つの文字。分けない文字は `None`。
///
/// # 契約
/// - 拒む: MB_COMPOSITE が分けない文字なら `None`
/// - 後: 実機の MB_COMPOSITE が作る二つの文字 @test(sake::guests cp932::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u16) -> Option<[u16; 2]>)]
pub fn decompose(unit: u16) -> Option<[u16; 2]> {
    COMPOSITE.binary_search_by_key(&unit, |(key, _)| *key).ok().and_then(|at| COMPOSITE.get(at)).map(|(_, parts)| *parts)
}

/// 先頭のバイトかどうか (`IsDBCSLeadByteEx`)。先頭のバイトは続いた二つの範囲なので、表を引かずに比べる
/// (範囲が表と同じことは、build.rs が全てのバイトについてコンパイルのときに確かめさせる)。
///
/// # 契約
/// - 後: 実機の IsDBCSLeadByteEx(932, byte) と同じ @test(sake::guests cp932::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> bool)]
pub const fn is_lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// UTF-16 の一文字の変換 (`best_fit` なら似た文字に置き換える、既定の動き)。
///
/// # 契約
/// - 後: 実機の WideCharToMultiByte(932) の一文字の結果 (`best_fit` が偽なら WC_NO_BEST_FIT_CHARS)。表に無い文字は `Default` @test(every_strict_encoding_decodes_back)
#[must_use]
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u16, bool) -> Encoded)]
pub fn encode(unit: u16, best_fit: bool) -> Encoded {
    // ASCII はどちらの変換でも同じバイト (guest/cp932.golden)。ゲームの文字列のほとんどなので表を引かない。
    if let Ok(byte) = u8::try_from(unit)
        && byte.is_ascii()
    {
        return Encoded::One(byte);
    }
    let found = ENCODE.binary_search_by_key(&unit, |(key, _, _)| *key).ok().and_then(|at| ENCODE.get(at));
    match found {
        Some((_, best, _)) if best_fit => *best,
        Some((_, _, strict)) => *strict,
        None => Encoded::Default,
    }
}

/// 256 個の表の `byte` の位置 (u8 は表の外を指さないので、最初の要素へ落ちることは無い)。
///
/// # 契約
/// - 後: `table` の `byte` 番目の要素 (u8 は 256 個の表の外を指さない) @test(every_strict_encoding_decodes_back)
///
/// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<T>(&[T; 256], u8) -> T)]
fn at<T: Copy>(table: &[T; 256], byte: u8) -> T {
    let [first, ..] = *table;
    table.get(usize::from(byte)).copied().unwrap_or(first)
}
