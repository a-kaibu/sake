//! 16 ビットと 32 ビットで欄の幅だけが違う構造体。
//!
//! 構造体は欄の並びで表す。並びの順は両方の幅で同じで、間に詰め物は無い。

use crate::names::Names;

/// 構造体の欄 (16 ビットでの形)。32 ビットでは、バイトの並びの他は全て 4 バイトである。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// 符号のある 16 ビット。
    Int,
    /// 符号の無い 16 ビット。
    Word,
    /// 32 ビット。
    Long,
    /// ハンドル。
    Handle,
    /// 名前か番号を指す far ポインター。
    Far,
    /// モジュールの実体。
    Instance,
    /// どちらの幅でも同じバイトの並び。
    Bytes(u8),
}

use Field::{Bytes, Far, Handle, Instance, Int, Long, Word};

/// `RECT`
pub const RECT: &[Field] = &[Int; 4];
/// `POINT`
pub const POINT: &[Field] = &[Int; 2];
/// `MINMAXINFO`
pub const MINMAX: &[Field] = &[Int; 10];
/// `PAINTSTRUCT`
pub const PAINT: &[Field] = &[Handle, Int, Int, Int, Int, Int, Int, Int, Bytes(16)];
/// `WINDOWPOS`
pub const POSITION: &[Field] = &[Handle, Handle, Int, Int, Int, Int, Word];
/// `NCCALCSIZE_PARAMS` の三つの長方形
pub const RECTS: &[Field] = &[Int; 12];
/// `CREATESTRUCT`
pub const CREATE: &[Field] = &[Long, Instance, Handle, Handle, Int, Int, Int, Int, Long, Far, Far, Long];
/// `DRAWITEMSTRUCT`
pub const DRAW_ITEM: &[Field] = &[Word, Word, Int, Word, Word, Handle, Handle, Int, Int, Int, Int, Long];
/// `MEASUREITEMSTRUCT`
pub const MEASURE_ITEM: &[Field] = &[Word, Word, Int, Word, Word, Long];
/// `DELETEITEMSTRUCT`
pub const DELETE_ITEM: &[Field] = &[Word, Word, Int, Handle, Long];

/// 変換できない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// バイトの数が欄の並びと合わない。
    Length,
    /// 16 ビットの番号が尽きた。
    Numbers,
    /// far ポインターの指す所が無い。
    Pointer,
}

/// 欄の値を変えるのに要る、プログラムの側の対応。
pub trait Process: Names {
    /// モジュールの実体の、16 ビットと 32 ビットの値。
    ///
    /// # 契約
    /// - 後: 同じモジュールを指す二つの値
    ///
    /// 篩型で絞らない: 値はモジュールの置き場所で決まる
    #[flux_rs::spec(fn(&Self) -> (u16, u32))]
    fn instance(&self) -> (u16, u32);

    /// 名前か番号を指す far ポインター `far` の 32 ビットの形。
    ///
    /// # 契約
    /// - 拒む: セレクターが塊を指していなければ `None`
    /// - 後: 上位 16 ビットが 0 の番号はそのまま、名前は 32 ビットから読める番地
    ///
    /// 篩型で絞らない: ポインターはプログラムが渡したまま (指す所が無ければ None で返す)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    fn name(&self, far: u32) -> Option<u32>;
}

impl Field {
    /// 16 ビットの形のバイト数。
    ///
    /// # 契約
    /// - 後: 16 ビットの構造体で占めるバイト数 @test(lengths_match_the_headers)
    ///
    /// 篩型で絞らない: 欄の種類ごとの定数
    #[flux_rs::spec(fn(Self) -> usize)]
    fn thin(self) -> usize {
        match self {
            Int | Word | Handle | Instance => 2,
            Long | Far => 4,
            Bytes(len) => usize::from(len),
        }
    }

    /// 32 ビットの形のバイト数。
    ///
    /// # 契約
    /// - 後: 32 ビットの構造体で占めるバイト数 @test(lengths_match_the_headers)
    ///
    /// 篩型で絞らない: 欄の種類ごとの定数
    #[flux_rs::spec(fn(Self) -> usize)]
    fn wide(self) -> usize {
        match self {
            Int | Word | Handle | Instance | Long | Far => 4,
            Bytes(len) => usize::from(len),
        }
    }
}

/// 構造体 `fields` の 16 ビットの形のバイト数。
///
/// # 契約
/// - 後: 欄のバイト数の和 @test(lengths_match_the_headers)
///
/// 篩型で絞らない: 欄の並びはこの crate の表
#[flux_rs::spec(fn(&[Field]) -> usize)]
#[must_use]
pub fn thin_len(fields: &[Field]) -> usize {
    fields.iter().fold(0, |sum, field| sum.saturating_add(field.thin()))
}

/// 構造体 `fields` の 32 ビットの形のバイト数。
///
/// # 契約
/// - 後: 欄のバイト数の和 @test(lengths_match_the_headers)
///
/// 篩型で絞らない: 欄の並びはこの crate の表
#[flux_rs::spec(fn(&[Field]) -> usize)]
#[must_use]
pub fn wide_len(fields: &[Field]) -> usize {
    fields.iter().fold(0, |sum, field| sum.saturating_add(field.wide()))
}

/// 値の下位と上位の 16 ビット。
///
/// # 契約
/// - 後: `value` を 0x10000 で割った余りと商 @kani(plain_values_survive_both_ways)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u32) -> (u16, u16))]
pub(crate) const fn halves(value: u32) -> (u16, u16) {
    let [a, b, c, d] = value.to_le_bytes();
    (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
}

/// 16 ビットの符号つきの値 `value` の、32 ビットの形。
///
/// # 契約
/// - 後: 符号を広げた値 @kani(plain_values_survive_both_ways)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u16) -> u32)]
#[must_use]
pub fn signed(value: u16) -> u32 {
    i32::from(value.cast_signed()).cast_unsigned()
}

/// 32 ビットの符号つきの値 `value` の、16 ビットの形。
///
/// # 契約
/// - 後: 16 ビットに入る値はそのまま、入らない値は近い方の端 @kani(plain_values_survive_both_ways)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u32) -> u16)]
#[must_use]
pub fn clamped(value: u32) -> u16 {
    let near = value.cast_signed().clamp(i32::from(i16::MIN), i32::from(i16::MAX));
    halves(near.cast_unsigned()).0
}

/// バイトの並び `bytes` の頭から `len` バイトを取った値。4 バイトより多い分は値に入らない。
///
/// # 契約
/// - 拒む: `bytes` が `len` より短ければ [`Misfit::Length`]
/// - 後: 取ったバイトと、リトルエンディアンの値と、残り @test(structures_keep_their_values)
///
/// 篩型で絞らない: 長さは欄の並びで決まる (短ければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize) -> Result<(&[u8], u32, &[u8]), Misfit>)]
fn take(bytes: &[u8], len: usize) -> Result<(&[u8], u32, &[u8]), Misfit> {
    let (head, tail) = bytes.split_at_checked(len).ok_or(Misfit::Length)?;
    let mut word = [0; 4];
    for (to, from) in word.iter_mut().zip(head) {
        *to = *from;
    }
    Ok((head, u32::from_le_bytes(word), tail))
}

/// 構造体 `fields` の 16 ビットの形 `bytes` を、32 ビットの形にする。
///
/// # 契約
/// - 拒む: 長さが合わなければ [`Misfit::Length`]、名前の far ポインターが指す所が無ければ [`Misfit::Pointer`]
/// - 後: 同じ値の 32 ビットの形 @test(structures_keep_their_values)
///
/// 篩型で絞らない: バイト列はプログラムのメモリのまま (合わなければ Err で返す)
#[flux_rs::spec(fn(&P, &[Field], &[u8]) -> Result<Vec<u8>, Misfit>)]
pub fn widen<P: Process>(process: &P, fields: &[Field], bytes: &[u8]) -> Result<Vec<u8>, Misfit> {
    let mut out = Vec::with_capacity(wide_len(fields));
    let mut rest = bytes;
    for field in fields {
        let (head, value, tail) = take(rest, field.thin())?;
        rest = tail;
        let value = match field {
            Int => signed(halves(value).0),
            Word | Long => value,
            Handle => process.wide(halves(value).0),
            Far => process.name(value).ok_or(Misfit::Pointer)?,
            Instance if value == 0 => 0,
            Instance => process.instance().1,
            Bytes(_) => {
                out.extend_from_slice(head);
                continue;
            }
        };
        out.extend_from_slice(&value.to_le_bytes());
    }
    if rest.is_empty() { Ok(out) } else { Err(Misfit::Length) }
}

/// 構造体 `fields` の 32 ビットの形 `bytes` を、16 ビットの形にする。
///
/// # 契約
/// - 拒む: 長さが合わなければ [`Misfit::Length`]、ハンドルの番号が尽きれば [`Misfit::Numbers`]
/// - 後: 同じ値の 16 ビットの形。符号つきの欄は 16 ビットの端へ寄せ、[`Field::Far`] の欄は 0 (写しを置いた側が番地を入れる)
///   @test(structures_keep_their_values)
/// - 変える: process
/// - 失敗: 変えうる process — 前の欄のハンドルに付けた番号は残る @test(broken_structures_are_refused)
///
/// 篩型で絞らない: バイト列は 32 ビットの側のメモリのまま (合わなければ Err で返す)
#[flux_rs::spec(fn(&mut P, &[Field], &[u8]) -> Result<Vec<u8>, Misfit>)]
pub fn narrow<P: Process>(process: &mut P, fields: &[Field], bytes: &[u8]) -> Result<Vec<u8>, Misfit> {
    let mut out = Vec::with_capacity(thin_len(fields));
    let mut rest = bytes;
    for field in fields {
        let (head, value, tail) = take(rest, field.wide())?;
        rest = tail;
        let word = match field {
            Int => clamped(value),
            Word => halves(value).0,
            Handle => process.narrow(value).ok_or(Misfit::Numbers)?,
            Instance if value == 0 => 0,
            Instance => process.instance().0,
            Long | Bytes(_) => {
                out.extend_from_slice(head);
                continue;
            }
            Far => {
                out.extend_from_slice(&[0; 4]);
                continue;
            }
        };
        out.extend_from_slice(&word.to_le_bytes());
    }
    if rest.is_empty() { Ok(out) } else { Err(Misfit::Length) }
}

/// 16 ビットの側へ渡した構造体 `wide` に、16 ビットの側が変えた欄だけを `after` から写したもの。
///
/// 触られていない欄は、16 ビットに入らない値も元のまま残る。
///
/// # 契約
/// - 拒む: `wide`・`before`・`after` の長さが合わなければ [`Misfit::Length`]、変わった far ポインターが指す所が無ければ [`Misfit::Pointer`]
/// - 後: `before` (渡したときの 16 ビットの形) と `after` で違う欄は `after` の値、同じ欄は `wide` の値 @test(untouched_fields_keep_wide_values)
///
/// 篩型で絞らない: バイト列はメモリのまま (合わなければ Err で返す)
#[flux_rs::spec(fn(&P, &[Field], &[u8], &[u8], &[u8]) -> Result<Vec<u8>, Misfit>)]
pub fn merge<P: Process>(process: &P, fields: &[Field], wide: &[u8], before: &[u8], after: &[u8]) -> Result<Vec<u8>, Misfit> {
    let mut out = Vec::with_capacity(wide.len());
    let (mut wide, mut before, mut after) = (wide, before, after);
    for field in fields {
        let (kept, _, wide_rest) = take(wide, field.wide())?;
        let (old, _, before_rest) = take(before, field.thin())?;
        let (new, _, after_rest) = take(after, field.thin())?;
        (wide, before, after) = (wide_rest, before_rest, after_rest);
        if old == new {
            out.extend_from_slice(kept);
        } else {
            out.extend(widen(process, core::slice::from_ref(field), new)?);
        }
    }
    if wide.is_empty() && before.is_empty() && after.is_empty() { Ok(out) } else { Err(Misfit::Length) }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
