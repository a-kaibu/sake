//! SID の文字 (advapi32 の `ConvertSidToStringSidA/W`・`ConvertStringSidToSidA/W`)。
//!
//! 文字は `S-版-権限-部分-部分...` か、2 文字の短い名前 (`BA` など)。読み方は Windows 実機 (guest/sids.golden の parse と
//! guest/sidtext.golden) のとおり: 数は 10 進か 0x の 16 進で、部分は 32 ビットを超えれば 0xFFFFFFFF に止まり、版は 255 まで、
//! 権限は 48 ビットまで。部分の後に `)`・`,`・`;` があれば失敗だが、受け取り先へ NULL を書く。

use sake::end::End;
use sake::guest::{Va, le_bytes, len32};
use sake::text::Wide;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use crate::{Advapi32, needs};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::cases::Advapi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use super::memory::read_valid;
use sake_advapi32_core::sid::REVISION;
use sake_advapi32_core::sid::text::{Parsed, parse, text_of};

/// SID の文字の関数。
pub static APIS: [Api; 4] = [
    api!(Advapi32, "ConvertSidToStringSidA", convert_sid_to_string_sid_a),
    api!(Advapi32, "ConvertSidToStringSidW", convert_sid_to_string_sid_w),
    api!(Advapi32, "ConvertStringSidToSidA", convert_string_sid_to_sid_a),
    api!(Advapi32, "ConvertStringSidToSidW", convert_string_sid_to_sid_w),
];

/// 読む文字の数の上限 (部分は 2 文字以上なので、収まる文字の部分の数は 255 を超えない)。
const LONGEST: usize = 512;
/// `bytes` をプロセスのヒープの新しいブロックに置いて、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `api` の `Unsupported`。`out` に触れなければ access violation の返事
/// - 後: TRUE を返して最後のエラーを 0 にする @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, &[u8], Va) -> Result<Reply, End>)]
fn hand_over(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, bytes: &[u8], out: Va) -> Result<Reply, End> {
    let size = len32(bytes.len()).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(size)?.ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, Advapi32Case::UnwritableReceiver)?;
    if let Err(reply) = ctx.write_or_raise(out, &block.to_le_bytes())? {
        return Ok(reply);
    }
    ctx.fail(WinError::SUCCESS, TRUE)
}

/// SID の文字 (文字の幅を決める前)。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 文字。SID か `out` が NULL なら ERROR_INVALID_PARAMETER、読めないか正しくないか版が 1 でない SID なら ERROR_INVALID_SID の FALSE の返事 @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, Va) -> Result<Result<String, Reply>, End>)]
fn sid_text(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va, out: Va) -> Result<Result<String, Reply>, End> {
    if sid.get() == 0 || out.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE).map(Err);
    }
    // IsValidSid は版の下の 4 ビットだけを見るが、ここは 1 だけを受け付ける (guest/sidtext.golden の revision17)。
    match read_valid(ctx, sid)? {
        Some(bytes) if bytes.first() == Some(&REVISION) => Ok(Ok(text_of(&bytes))),
        Some(_) | None => ctx.fail(WinError::INVALID_SID, FALSE).map(Err),
    }
}

/// 読んだ文字 `text` を SID にして `out` へ渡す。
///
/// # 契約
/// - 拒む: [`hand_over`] と同じ
/// - 後: [`parse`] の SID のブロックを渡す ([`hand_over`])。`Refused` は触れずに、`Cleared` は NULL を書いて、ERROR_INVALID_SID で FALSE @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, &Wide, Va) -> Result<Reply, End>)]
fn sid_from(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, text: &Wide, out: Va) -> Result<Reply, End> {
    match parse(text.units()) {
        Parsed::Sid(bytes) => return hand_over(ctx, api, &bytes, out),
        Parsed::Cleared => {
            if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
                return Ok(reply);
            }
        }
        Parsed::Refused => {}
    }
    ctx.fail(WinError::INVALID_SID, FALSE)
}

/// # 契約
/// - 拒む: [`sid_text`]・[`hand_over`] と同じ
/// - 後: SID の文字と終わりの 0 を新しいブロックに置いて渡す @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va)) -> Result<Reply, End>)]
fn convert_sid_to_string_sid_a(ctx: &mut Ctx<'_, '_, Advapi32>, (sid, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "ConvertSidToStringSidA";
    match sid_text(ctx, sid, out)? {
        Ok(text) => hand_over(ctx, API, &[text.as_bytes(), &[0]].concat(), out),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 512 文字を超える文字と、[`sid_from`] の断るものは `Unsupported`。読めなければ access violation の返事
/// - 後: NULL の引数は ERROR_INVALID_PARAMETER で FALSE。他は [`sid_from`] @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va)) -> Result<Reply, End>)]
fn convert_string_sid_to_sid_a(ctx: &mut Ctx<'_, '_, Advapi32>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "ConvertStringSidToSidA";
    let at = ctx.at();
    if text.get() == 0 || out.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let bytes = match abi::read_name(ctx.process(), ctx.env(), text, LONGEST, unsupported(API, Advapi32Case::SidTextOver512)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let units = Wide::new(needs::wide(ctx, &bytes).ok_or(unsupported(API, Advapi32Case::UnreadableName))?);
    sid_from(ctx, API, &units, out)
}

/// # 契約
/// - 拒む: [`sid_text`]・[`hand_over`] と同じ
/// - 後: SID の文字と終わりの 0 を新しいブロックに置いて渡す @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va)) -> Result<Reply, End>)]
fn convert_sid_to_string_sid_w(ctx: &mut Ctx<'_, '_, Advapi32>, (sid, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "ConvertSidToStringSidW";
    match sid_text(ctx, sid, out)? {
        Ok(text) => hand_over(ctx, API, &le_bytes(&text.encode_utf16().chain([0]).collect::<Vec<u16>>()), out),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 512 文字を超える文字と、[`sid_from`] の断るものは `Unsupported`。読めなければ access violation の返事
/// - 後: NULL の引数は ERROR_INVALID_PARAMETER で FALSE。他は [`sid_from`] @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va)) -> Result<Reply, End>)]
fn convert_string_sid_to_sid_w(ctx: &mut Ctx<'_, '_, Advapi32>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "ConvertStringSidToSidW";
    let at = ctx.at();
    if text.get() == 0 || out.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let units = match abi::read_wide(ctx.process(), ctx.env(), text, LONGEST).or_raise(at)? {
        Ok(Some(units)) => units,
        Ok(None) => return Err(unsupported(API, Advapi32Case::SidTextOver512)),
        Err(reply) => return Ok(reply),
    };
    sid_from(ctx, API, &units, out)
}
