//! 番号の順の比べ方 (kernel32 の `CompareStringOrdinal`)。
//!
//! Windows 実機 (guest/localeids.golden の ordinal) で測った: UTF-16 の単位を番号の順に比べ、大文字と小文字を区別しなければ
//! 各単位を大文字 (LCMAP_UPPERCASE と同じ写し) にしてから比べる。サロゲートも一単位ずつ。同じ所まで同じなら短い方が前。
//! 違う単位より後ろは読まない。

#[cfg(kani)]
mod proofs;

use std::cmp::Ordering;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Kernel32;
use super::compare::cstr;
use super::ctype::upper;

/// 番号の順に比べる関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "CompareStringOrdinal", compare_string_ordinal)];

/// 終わりの 0 まで読む文字列の長さの上限 (Windows の UNICODE_STRING に収まる単位の数)。
const MAX_TEXT: usize = 0x7FFF;

/// 単位の並び `one` と `two` の順。
///
/// # 契約
/// - 後: 初めに違う単位の番号の順 (`fold` なら [`upper`] にした番号)。違う単位が無ければ長さの順 @kani(ordinal_order) @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16], &[u16], bool) -> Ordering)]
fn order(one: &[u16], two: &[u16], fold: bool) -> Ordering {
    if fold { one.iter().map(|unit| upper(*unit)).cmp(two.iter().map(|unit| upper(*unit))) } else { one.cmp(two) }
}

/// 比べる文字列の引数。
#[derive(Clone, Copy)]
struct Text {
    /// 番地。
    at: Va,
    /// 単位の数。
    count: u32,
}

/// 番地 `at` と長さの引数 `length` の文字列。
///
/// # 契約
/// - 拒む: 終わりの 0 が [`MAX_TEXT`] 単位までに無ければ `Unsupported`
/// - 後: 長さが -1 なら終わりの 0 の前まで数える。NULL の番地と -1 より小さい長さは ERROR_INVALID_PARAMETER の答え、読めなければアクセス違反の返事 @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの番地と長さはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Result<Text, Reply>, End>)]
fn measured(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32, length: u32) -> Result<Result<Text, Reply>, End> {
    let signed = length.cast_signed();
    if at == 0 || signed < -1 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0).map(Err);
    }
    let from = Va::new(at);
    if signed >= 0 {
        return Ok(Ok(Text { at: from, count: length }));
    }
    let caller = ctx.at();
    let text = match abi::read_wide(ctx.process(), ctx.env(), from, MAX_TEXT).or_raise(caller)? {
        Ok(text) => text.ok_or(unsupported("CompareStringOrdinal", Kernel32Case::TextTooLong))?,
        Err(reply) => return Ok(Err(reply)),
    };
    let count = u32::try_from(text.units().len()).map_err(|_| unsupported("CompareStringOrdinal", Kernel32Case::TextTooLong))?;
    Ok(Ok(Text { at: from, count }))
}

/// 一度に読む単位の数。
const CHUNK: u32 = 64;

/// `CompareStringOrdinal(一つ目, その長さ, 二つ目, その長さ, 大文字と小文字を区別しないか)`。
///
/// # 契約
/// - 拒む: 長さが -1 で長すぎる文字列は `Unsupported`。違う単位までに読めない所があればアクセス違反の返事
/// - 後: 前なら 1、同じなら 2、後なら 3 で、最後のエラーは変えない。NULL の文字列・-1 より小さい長さ・0 と 1 の他の旗は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn compare_string_ordinal(ctx: &mut Ctx<'_, '_, Kernel32>, (one, one_length, two, two_length, fold): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if fold > 1 || two == 0 || two_length.cast_signed() < -1 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let one = match measured(ctx, one, one_length)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let two = match measured(ctx, two, two_length)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let shared = one.count.min(two.count);
    let mut done = 0_u32;
    // まとめて読めなければ、違う単位が読めない所より前にあるかを一単位ずつ確かめる。
    let mut step = CHUNK;
    while done < shared {
        let count = step.min(shared.saturating_sub(done));
        let from = done.wrapping_mul(2);
        let pair = match read_pair(ctx, one.at.wrapping_add(from), two.at.wrapping_add(from), count)? {
            Ok(pair) => pair,
            Err(_) if step > 1 => {
                step = 1;
                continue;
            }
            Err(reply) => return Ok(reply),
        };
        match order(&pair.0, &pair.1, fold == 1) {
            Ordering::Equal => done = done.saturating_add(count),
            other @ (Ordering::Less | Ordering::Greater) => return Ok(Reply::Return(cstr(other))),
        }
    }
    Ok(Reply::Return(cstr(one.count.cmp(&two.count))))
}

/// 番地 `one` と `two` の `count` 単位ずつ。
///
/// # 契約
/// - 拒む: 読めなければ (一つ目が先) アクセス違反の返事
/// - 後: 二つの単位の並び @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの番地と長さはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, Va, u32) -> Result<Result<(Vec<u16>, Vec<u16>), Reply>, End>)]
fn read_pair(ctx: &mut Ctx<'_, '_, Kernel32>, one: Va, two: Va, count: u32) -> Result<Result<(Vec<u16>, Vec<u16>), Reply>, End> {
    let caller = ctx.at();
    let bytes = crate::guest::host_len(count.saturating_mul(2));
    let one = match abi::read_vec(ctx.process(), ctx.env(), one, bytes).or_raise(caller)? {
        Ok(one) => one,
        Err(reply) => return Ok(Err(reply)),
    };
    let two = match abi::read_vec(ctx.process(), ctx.env(), two, bytes).or_raise(caller)? {
        Ok(two) => two,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok((units(&one), units(&two))))
}

/// 小さい端のバイトの対の並び `bytes` の単位。
///
/// # 契約
/// - 後: 2 バイトずつの単位 (余りの 1 バイトは捨てる) @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<u16>)]
fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
}
