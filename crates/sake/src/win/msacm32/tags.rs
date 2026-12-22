//! 形式の種類の説明 (acmFormatTagDetailsA/W)。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use super::{Msacm32, own};
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, every, load, searched, touch};
use super::format::TAG_PCM;
use super::needs::{Text, narrowed, text};
use crate::end::End;
use crate::guest::{Va, host_len, le_bytes};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 形式の種類の関数。
pub static APIS: [Api; 2] = [
    api!(Msacm32, "acmFormatTagDetailsA", acm_format_tag_details_a, loads Unmeasured),
    api!(Msacm32, "acmFormatTagDetailsW", acm_format_tag_details_w, loads Unmeasured),
];

/// szFormatTag の文字の数。
const ROOM: u32 = 48;
/// 全ての駆動部から、扱う駆動部の無い形式の最も大きいものを聞いた答えの、dwFormatTagIndex・dwFormatTag・cbFormatSize・fdwSupport・
/// cStandardFormats。名前は PCM。
const NONE_LARGEST: [u32; 5] = [0, 1, 16, 0, 16];

/// 聞き方 (fdwDetails)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Query {
    /// ACM_FORMATTAGDETAILSF_INDEX: 駆動部の中の番号。
    Index,
    /// ACM_FORMATTAGDETAILSF_FORMATTAG: 形式の番号。
    Tag,
    /// ACM_FORMATTAGDETAILSF_LARGESTSIZE: 最も大きい形式。
    Largest,
}

/// 旗 `flags` の聞き方。
///
/// # 契約
/// - 拒む: ACM_FORMATTAGDETAILSF_QUERYMASK の外は MMSYSERR_INVALFLAG、中の知らない値は MMSYSERR_NOTSUPPORTED
/// - 後: 0・1・2 の聞き方 @kani(acm_tag_queries) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<Query, u32>)]
const fn query(flags: u32) -> Result<Query, u32> {
    match flags {
        0 => Ok(Query::Index),
        1 => Ok(Query::Tag),
        2 => Ok(Query::Largest),
        3..=15 => Err(NOTSUPPORTED),
        16.. => Err(INVALFLAG),
    }
}

/// 構造体のバイト数。
///
/// # 契約
/// - 後: 六つの語と、文字の欄 @kani(acm_tag_queries)
///
/// 篩型で絞らない: 決まった二つの数
#[flux_rs::spec(fn(Text) -> u32)]
const fn full(kind: Text) -> u32 {
    match kind {
        Text::Ansi => 24 + ROOM,
        Text::Wide => 24 + ROOM * 2,
    }
}

/// 一つの答え: dwFormatTagIndex から cStandardFormats までの語と szFormatTag。
type Row = ([u32; 5], &'static [u8]);

/// 駆動部 `driver` の形式の種類と、その中の番号。
///
/// # 契約
/// - 後: 番号の順 @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: 実機の語はどの値でも (写すだけ)
#[flux_rs::spec(fn(&AcmDriver) -> Vec<_>)]
fn rows(driver: &AcmDriver) -> Vec<Row> {
    (0u32..).zip(driver.tags).map(|(index, ([tag, size, support, count], name))| ([index, *tag, *size, *support, *count], *name)).collect()
}

/// `rows` の中の、形式 `tag` (0 ならどれでも) の最も大きいもの。同じ大きさなら初めのもの。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 他のどれも cbFormatSize が大きくない @test(sake::guests acmadmin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 実機の語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Vec<_>, u32) -> Option<_>)]
fn largest(rows: Vec<Row>, tag: u32) -> Option<Row> {
    let mut best: Option<Row> = None;
    for row in rows {
        let ([_, own, size, ..], _) = row;
        if (tag == 0 || own == tag) && best.is_none_or(|([_, _, most, ..], _)| size > most) {
            best = Some(row);
        }
    }
    best
}

/// 引数を検めて答える。
///
/// # 契約
/// - 拒む: 読めないか書けない `out`、直せない文字列なら `api` の `End`
/// - 後: NULL の `out` と小さい cbStruct は MMSYSERR_INVALPARAM、[`query`] の拒む旗はその答え、番号 0 の形式を聞けば MMSYSERR_INVALPARAM、知らない駆動部は MMSYSERR_INVALHANDLE。駆動部が NULL なら番号では聞けず (MMSYSERR_INVALHANDLE)、形式は PCM の変換を初めに探し、最も大きいものは全ての駆動部から選ぶ。扱う駆動部の無い形式は ACMERR_NOTPOSSIBLE で、最も大きいものだけは [`NONE_LARGEST`]。他は語と名前を書いて MMSYSERR_NOERROR @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか `out` を書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Text, (u32, u32, u32)) -> Result<Reply, End>)]
fn describe(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, kind: Text, (handle, out, flags): (u32, u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let size: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(out)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    if size < full(kind) {
        return Ok(Reply::Return(INVALPARAM));
    }
    let query = match query(flags) {
        Ok(query) => query,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    let [index, tag]: [u32; 2] = abi::read_value(ctx.process(), ctx.env(), Va::new(out.wrapping_add(4))).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    if query == Query::Tag && tag == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let state = ctx.dll();
    let driver = state.opened(handle);
    if driver.is_none() && (handle != 0 || query == Query::Index) && !state.opened_own.contains_key(&handle) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    load(ctx)?;
    if let Some(reply) = own::describe_tag(ctx, api, (handle, out, flags), (index, tag), kind)? {
        return Ok(reply);
    }
    let row = if let Some(driver) = driver {
        let own = rows(driver);
        let row = match query {
            Query::Index => own.into_iter().find(|([at, ..], _)| *at == index),
            Query::Tag => own.into_iter().find(|([_, known, ..], _)| *known == tag),
            Query::Largest => largest(own, tag),
        };
        if row.is_some() || query != Query::Tag {
            touch(ctx, driver)?;
        }
        row
    } else {
        ctx.set_last_error(WinError::SUCCESS)?;
        match query {
            Query::Index | Query::Tag => searched().into_iter().flat_map(|(_, driver)| rows(driver)).find(|([_, known, ..], _)| *known == tag),
            Query::Largest => largest(every().into_iter().flat_map(|(_, driver)| rows(driver)).collect(), tag).or_else(|| nothing().map(|name| (NONE_LARGEST, name))),
        }
    };
    let Some((words, name)) = row else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    let mut bytes = le_bytes(&words);
    bytes.extend(text(ctx, name, kind, host_len(ROOM)).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out.wrapping_add(4)), &bytes).or_unsupported(api, Msacm32Case::UnwritableOut)?;
    Ok(Reply::Return(NOERROR))
}

/// 駆動部の答えた ACMFORMATTAGDETAILSW `block` の、dwFormatTagIndex から後を文字の種類 `kind` にする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない名前なら `None`
/// - 後: 語はそのまま。名前は初めの 0 までを直し、後ろは 0 @test(sake::guests acmuser::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (短ければ 0)
#[flux_rs::spec(fn(&Ctx<Msacm32>, Vec<u8>, Text) -> Option<Vec<u8>>)]
pub(super) fn converted(ctx: &Ctx<'_, '_, Msacm32>, block: Vec<u8>, kind: Text) -> Option<Vec<u8>> {
    let mut bytes = match kind {
        Text::Wide => block,
        Text::Ansi => narrowed(ctx, &block, 24, &[ROOM])?,
    };
    // cbStruct は呼び手の書いたまま。
    bytes.drain(..4.min(bytes.len()));
    Some(bytes)
}

/// [`NONE_LARGEST`] の名前。
///
/// # 契約
/// - 拒む: PCM を扱う駆動部が無ければ `None`
/// - 後: PCM の変換の付けた PCM の名前 @test(sake::guests acmadmin::the_default_host_matches_windows)
#[flux_rs::spec(fn() -> Option<&[u8]>)]
fn nothing() -> Option<&'static [u8]> {
    searched().into_iter().flat_map(|(_, driver)| driver.tags).find(|([tag, ..], _)| *tag == u32::from(TAG_PCM)).map(|(_, name)| *name)
}

/// acmFormatTagDetailsA。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: [`describe`] の答えで、名前は既定の ANSI のコードページ @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか出力先を書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_format_tag_details_a(ctx: &mut Ctx<'_, '_, Msacm32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    describe(ctx, "acmFormatTagDetailsA", Text::Ansi, args)
}

/// acmFormatTagDetailsW。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: [`describe`] の答えで、名前は UTF-16 @test(sake::guests acmadmin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか出力先を書いた後で止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_format_tag_details_w(ctx: &mut Ctx<'_, '_, Msacm32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    describe(ctx, "acmFormatTagDetailsW", Text::Wide, args)
}
